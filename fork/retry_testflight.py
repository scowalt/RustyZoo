import json
import os
import subprocess
import time
from pathlib import Path

REPO = "scowalt/RustyZoo"
WORKFLOW = "fork-testflight.yml"
MAX_ATTEMPTS = 24
ANNOTATION_DELAYS = (0, 5, 10, 15, 30, 30, 30)
UPLOADS = {
    "upload (ios, IOS_PROFILE, target/ios-store/RustyZoo.ipa)",
    "upload (macos, MAS_PROFILE, target/store/RustyZoo.pkg)",
}
NO_RUNNER = "The job was not acquired by Runner of type hosted even after multiple attempts"


def api(path):
    result = subprocess.run(["gh", "api", f"repos/{REPO}/{path}"], check=True, stdout=subprocess.PIPE)
    return json.loads(result.stdout)


def unassigned_upload(job):
    return (
        job["name"] in UPLOADS
        and job["status"] == "completed"
        and job["conclusion"] in ("cancelled", "failure")
        and job["runner_id"] in (0, None)
        and not job.get("runner_name")
        and job["steps"] == []
    )


def retry_args(run_id, attempt):
    response = api(f"actions/runs/{run_id}/attempts/{attempt}/jobs")
    pending = {
        job["id"]: job
        for job in response["jobs"]
        if job["run_id"] == run_id and job["run_attempt"] == attempt and unassigned_upload(job)
    }
    missed = []
    for delay in ANNOTATION_DELAYS:
        if not pending:
            break
        job_ids = list(pending)
        if delay:
            print(f"Waiting {delay}s for failure annotations on jobs {job_ids}.", flush=True)
            time.sleep(delay)
        for job_id in job_ids:
            annotations = api(f"check-runs/{job_id}/annotations")
            failures = {a["message"] for a in annotations if a["annotation_level"] == "failure"}
            if not failures:
                continue
            job = pending.pop(job_id)
            if failures == {NO_RUNNER}:
                missed.append(job)
    if pending:
        print(f"Timed out waiting for failure annotations on jobs {list(pending)}.")

    if len(missed) == 1:
        return ["--job", str(missed[0]["id"])]
    if response["total_count"] == 2 and {job["name"] for job in missed} == UPLOADS:
        return [str(run_id), "--failed"]
    return []


def failed(run):
    return run["status"] == "completed" and run["conclusion"] == "failure"


def main(run):
    run_id, attempt = run["id"], run["run_attempt"]
    label = f"run {run_id} attempt {attempt}"
    if not (
        failed(run)
        and run["repository"]["full_name"] == REPO
        and run["head_repository"]["full_name"] == REPO
        and run["head_branch"] == "master"
        and run["path"] == f".github/workflows/{WORKFLOW}"
        and run["event"] in ("push", "schedule", "workflow_dispatch")
    ):
        print(f"Skipping {label}: not a failed TestFlight run on master.")
        return

    args = retry_args(run_id, attempt)
    if not args:
        print(f"Skipping {label}: no safe retry for a missing hosted runner.")
        return

    runs = api(f"actions/workflows/{WORKFLOW}/runs?branch=master&per_page=1")["workflow_runs"]
    if not runs or runs[0]["id"] != run_id or runs[0]["run_attempt"] != attempt or not failed(runs[0]):
        print(f"Skipping {label}: no longer the latest failed attempt on master.")
        return
    if attempt >= MAX_ATTEMPTS:
        raise SystemExit(f"::error::No hosted runner for {label}. Automatic retries stopped.")

    subprocess.run(["gh", "run", "rerun", *args, "--repo", REPO], check=True)
    print(f"No hosted runner for {label}. Requested a retry with {' '.join(args)}.")


if __name__ == "__main__":
    main(json.loads(Path(os.environ["GITHUB_EVENT_PATH"]).read_text())["workflow_run"])
