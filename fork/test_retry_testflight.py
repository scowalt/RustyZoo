import json
import subprocess
import unittest
from contextlib import redirect_stdout
from unittest.mock import Mock, patch

import retry_testflight

REPO = "scowalt/RustyZoo"
IOS = "upload (ios, IOS_PROFILE, target/ios-store/RustyZoo.ipa)"
MACOS = "upload (macos, MAS_PROFILE, target/store/RustyZoo.pkg)"
MISSING = "The job was not acquired by Runner of type hosted even after multiple attempts"


class RetryTestFlight(unittest.TestCase):
    def setUp(self):
        self.event = dict(
            id=42, run_attempt=1, status="completed", conclusion="failure", event="push",
            name="TestFlight (fork)", path=".github/workflows/fork-testflight.yml", head_branch="master",
            repository={"full_name": REPO}, head_repository={"full_name": REPO},
        )
        self.latest = self.event.copy()
        self.ios = dict(
            id=101, run_id=42, run_attempt=1, name=IOS, status="completed",
            conclusion="cancelled", runner_id=0, steps=[],
        )
        self.mac = dict(self.ios, id=102, name=MACOS)
        self.jobs = [self.ios, self.mac]
        self.annotations = [{"annotation_level": "failure", "message": MISSING}]
        self.ios_annotations = Mock(return_value=self.annotations)
        self.mac_annotations = Mock(return_value=self.annotations)
        self.sleep = Mock()

    def check_retry(self, *expected):
        attempt = self.event["run_attempt"]
        responses = {
            f"actions/runs/42/attempts/{attempt}/jobs": lambda: {"total_count": len(self.jobs), "jobs": self.jobs},
            "check-runs/101/annotations": self.ios_annotations,
            "check-runs/102/annotations": self.mac_annotations,
            "actions/workflows/fork-testflight.yml/runs?branch=master&per_page=1": lambda: {"workflow_runs": [self.latest]},
        }
        writes = []

        def gh(command, *, check, stdout=None):
            self.assertTrue(check)
            if command[:2] == ["gh", "api"]:
                path = command[2].removeprefix(f"repos/{REPO}/")
                return subprocess.CompletedProcess(command, 0, json.dumps(responses[path]()))
            writes.append(command)

        with patch("subprocess.run", side_effect=gh), patch("time.sleep", self.sleep), redirect_stdout(None):
            try:
                retry_testflight.main(self.event)
            finally:
                command = ["gh", "run", "rerun", *expected, "--repo", REPO]
                self.assertEqual(writes, [command] if expected else [])

    def test_both_platforms_missed_runners(self):
        self.ios["runner_id"] = None
        for event in ["push", "schedule", "workflow_dispatch"]:
            with self.subTest(event=event):
                self.event["event"] = event
                self.check_retry("42", "--failed")
                self.sleep.assert_not_called()

    def test_wait_for_mac_annotation_before_retrying_both_uploads(self):
        self.mac_annotations.side_effect = [[], self.annotations]
        self.check_retry("42", "--failed")
        self.sleep.assert_called_once()

    def test_wait_for_both_annotations_together(self):
        self.ios["conclusion"] = "failure"
        warning = {"annotation_level": "warning", "message": MISSING}
        self.ios_annotations.side_effect = [[], self.annotations]
        self.mac_annotations.side_effect = [[], [warning], self.annotations]
        self.check_retry("42", "--failed")
        self.assertEqual(self.sleep.call_count, 2)

    def test_timeout_retries_only_confirmed_runner_failures(self):
        self.mac_annotations.return_value = []
        for ios, expected in [(self.annotations, ("--job", "101")), ([], ())]:
            with self.subTest(ios_confirmed=bool(ios)):
                self.ios_annotations.return_value = ios
                self.sleep.reset_mock()
                self.check_retry(*expected)
                self.assertEqual(sum(wait.args[0] for wait in self.sleep.call_args_list), 120)

    def test_skip_upload_with_mixed_failure_reasons(self):
        other = {"annotation_level": "failure", "message": "The run was canceled by a user."}
        self.mac_annotations.side_effect = [[], [*self.annotations, other]]
        self.check_retry("--job", "101")
        self.sleep.assert_called_once()

    def test_skip_attempt_superseded_while_waiting(self):
        self.mac_annotations.side_effect = [[], self.annotations]
        self.sleep.side_effect = lambda _: self.latest.update(run_attempt=2)
        self.check_retry()

    def test_late_api_failure_aborts_retry(self):
        self.mac_annotations.side_effect = [[], subprocess.CalledProcessError(1, ["gh", "api"])]
        with self.assertRaises(subprocess.CalledProcessError):
            self.check_retry()

    def test_preserve_successful_ios_upload(self):
        self.ios.update(conclusion="success", runner_id=123, steps=[{"name": "Validate and upload to TestFlight"}])
        self.check_retry("--job", "102")

    def test_preserve_mac_signing_failure(self):
        self.mac.update(conclusion="failure", runner_id=123, steps=[{"name": "Import the certificate and the profile"}])
        self.check_retry("--job", "101")

    def test_never_rerun_all_failures_with_another_job(self):
        self.jobs.append(dict(self.mac, id=103, name="other"))
        self.check_retry()

    def test_only_unassigned_uploads_with_no_steps(self):
        for change in [
            dict(status="in_progress"), dict(conclusion="success"), dict(name="other"),
            dict(runner_id=123), dict(runner_name="Mac"), dict(steps=[{"name": "Set up job"}]),
            dict(run_attempt=2), dict(run_id=43),
        ]:
            with self.subTest(change=change):
                self.jobs = [dict(self.ios, **change)]
                self.check_retry()
                self.ios_annotations.assert_not_called()
                self.sleep.assert_not_called()

    def test_no_retry_for_user_cancellation_or_warning(self):
        cancelled = {"annotation_level": "failure", "message": "The run was canceled by a user."}
        self.ios_annotations.return_value = [cancelled]
        self.mac_annotations.return_value = [{"annotation_level": "warning", "message": MISSING}]
        self.check_retry()
        self.ios_annotations.assert_called_once()

    def test_only_failures_from_the_trusted_workflow(self):
        other = {"full_name": "someone/RustyZoo"}
        for change in [
            dict(conclusion="cancelled"), dict(event="pull_request"), dict(head_branch="topic"),
            dict(path="other.yml"), dict(head_repository=other), dict(repository=other),
        ]:
            with self.subTest(change=change):
                self.event = dict(self.latest, **change)
                self.check_retry()

    def test_skip_superseded_runs_and_attempts(self):
        for change in [dict(id=43), dict(run_attempt=2), dict(status="in_progress"), dict(conclusion="success")]:
            with self.subTest(change=change):
                self.latest = dict(self.event, **change)
                self.check_retry()

    def test_stop_at_24_attempts(self):
        for attempt in (23, 24):
            for record in (self.event, self.latest, self.ios, self.mac):
                record["run_attempt"] = attempt
            if attempt == 23:
                self.check_retry("42", "--failed")
            else:
                with self.assertRaises(SystemExit):
                    self.check_retry()
