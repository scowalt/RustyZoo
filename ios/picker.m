// The folder picker of the iOS build: SDL has no dialog on iOS. Shows the system's document picker
// for a folder; the answer goes to the engine (src/ios.rs) as the folder's path, or NULL when the
// picker was closed or no folder was picked. The access that the picker gives is never given
// up (the engine copies the files it needs once, then never uses the folder again).
#import <UIKit/UIKit.h>
#import <os/log.h>
#import <UniformTypeIdentifiers/UniformTypeIdentifiers.h>

static BOOL tapToBuildExhibitFences(UIUserInterfaceIdiom idiom) {
    return UIDevice.currentDevice.userInterfaceIdiom == idiom &&
           [NSBundle.mainBundle URLForResource:@"Settings" withExtension:@"bundle"] != nil &&
           [NSUserDefaults.standardUserDefaults boolForKey:@"TapToBuildExhibitFences"];
}

int rz_is_phone(void) {
    return tapToBuildExhibitFences(UIUserInterfaceIdiomPhone);
}

int rz_is_pad(void) {
    return tapToBuildExhibitFences(UIUserInterfaceIdiomPad);
}

extern void rustyzoo_ios_picked(const char *path);

@interface RZPickerDelegate : NSObject <UIDocumentPickerDelegate>
@end

// The picker holds its delegate weakly.
static RZPickerDelegate *delegate;

@implementation RZPickerDelegate
- (void)documentPicker:(UIDocumentPickerViewController *)controller didPickDocumentsAtURLs:(NSArray<NSURL *> *)urls {
    NSURL *url = urls.firstObject;
    if (url != nil) {
        // NO is no failure (a folder in the app's own Documents needs no scope): the engine tries
        // the copy, which reports a folder it cannot read.
        [url startAccessingSecurityScopedResource];
        rustyzoo_ios_picked(url.fileSystemRepresentation);
    } else {
        rustyzoo_ios_picked(NULL);
    }
}

- (void)documentPickerWasCancelled:(UIDocumentPickerViewController *)controller {
    rustyzoo_ios_picked(NULL);
}
@end

// The view controller on top of the key window, or nil.
static UIViewController *top_controller(void) {
    UIViewController *top = nil;
    for (UIScene *scene in UIApplication.sharedApplication.connectedScenes) {
        if (![scene isKindOfClass:UIWindowScene.class]) {
            continue;
        }
        for (UIWindow *window in ((UIWindowScene *)scene).windows) {
            if (window.isKeyWindow) {
                top = window.rootViewController;
            }
        }
    }
    while (top.presentedViewController != nil) {
        top = top.presentedViewController;
    }
    return top;
}

// Safe to call from any thread: the picker is shown by the main queue, which the game's event
// loop serves.
void rustyzoo_ios_pick_folder(void) {
    dispatch_async(dispatch_get_main_queue(), ^{
        UIViewController *top = top_controller();
        if (top == nil) {
            rustyzoo_ios_picked(NULL);
            return;
        }
        delegate = [[RZPickerDelegate alloc] init];
        UIDocumentPickerViewController *picker =
            [[UIDocumentPickerViewController alloc] initForOpeningContentTypes:@[ UTTypeFolder ]];
        picker.delegate = delegate;
        [top presentViewController:picker animated:YES completion:nil];
    });
}

// The Mods page of the launcher: the picker for `.ztd` and `.zip` files. It copies what is picked
// into the app first (asCopy), so no security scope is needed; each file's path goes to the
// engine (src/ios.rs). Closing the picker says nothing.
extern void rustyzoo_ios_picked_mod(const char *path);

@interface RZModsDelegate : NSObject <UIDocumentPickerDelegate>
@end

static RZModsDelegate *mods_delegate;

@implementation RZModsDelegate
- (void)documentPicker:(UIDocumentPickerViewController *)controller didPickDocumentsAtURLs:(NSArray<NSURL *> *)urls {
    for (NSURL *url in urls) {
        rustyzoo_ios_picked_mod(url.fileSystemRepresentation);
    }
}
@end

void rustyzoo_ios_pick_mods(void) {
    dispatch_async(dispatch_get_main_queue(), ^{
        UIViewController *top = top_controller();
        if (top == nil) {
            return;
        }
        NSMutableArray<UTType *> *types = [NSMutableArray arrayWithObject:UTTypeZIP];
        UTType *ztd = [UTType typeWithFilenameExtension:@"ztd"];
        if (ztd != nil) {
            [types addObject:ztd];
        }
        mods_delegate = [[RZModsDelegate alloc] init];
        UIDocumentPickerViewController *picker =
            [[UIDocumentPickerViewController alloc] initForOpeningContentTypes:types asCopy:YES];
        picker.allowsMultipleSelection = YES;
        picker.delegate = mods_delegate;
        [top presentViewController:picker animated:YES completion:nil];
    });
}

// The copy of the game files is the player's own and can be fetched again: it stays out of the
// iCloud and device backups (the saves are elsewhere and stay in). A failure is only a warning.
void rustyzoo_ios_exclude_from_backup(const char *path) {
    NSURL *url = [NSURL fileURLWithFileSystemRepresentation:path isDirectory:YES relativeToURL:nil];
    NSError *error = nil;
    if (![url setResourceValue:@YES forKey:NSURLIsExcludedFromBackupKey error:&error]) {
        NSLog(@"rustyzoo: warning: the game folder stays in the backup: %@", error);
    }
}

// A file that Files opens in place comes with a security scope that SDL's drop-file event does not
// start. The access is kept until the next such file (the engine reads the save once); the one
// before it is given up then. NO is no failure (a file in the app's own folder needs no scope).
static NSURL *scoped;

void rustyzoo_ios_open_scope(const char *path) {
    if (scoped != nil) {
        [scoped stopAccessingSecurityScopedResource];
        scoped = nil;
    }
    NSURL *url = [NSURL fileURLWithFileSystemRepresentation:path isDirectory:NO relativeToURL:nil];
    if ([url startAccessingSecurityScopedResource]) {
        scoped = url;
    }
}

// The lines of the log file also go to the system log (src/logfile.rs).
void rustyzoo_ios_log(const char *line) {
    os_log(OS_LOG_DEFAULT, "%{public}s", line);
}
