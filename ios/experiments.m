#import <UIKit/UIKit.h>
#include <stdbool.h>

static NSString *const tapFences = @"TapToBuildExhibitFences";

bool rz_experiments_available(bool *ipad) {
    UIUserInterfaceIdiom idiom = UIDevice.currentDevice.userInterfaceIdiom;
    *ipad = idiom == UIUserInterfaceIdiomPad;
    return (*ipad || idiom == UIUserInterfaceIdiomPhone) &&
        !NSProcessInfo.processInfo.isiOSAppOnMac &&
        [NSBundle.mainBundle URLForResource:@"Settings" withExtension:@"bundle"] != nil;
}

bool rz_experiments_enabled(void) {
    return [NSUserDefaults.standardUserDefaults boolForKey:tapFences];
}

void rz_experiments_save(bool enabled) {
    [NSUserDefaults.standardUserDefaults setBool:enabled forKey:tapFences];
}
