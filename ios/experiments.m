#import <UIKit/UIKit.h>
#include <stdbool.h>

static NSString *const tapFences = @"TapToBuildExhibitFences";

typedef struct {
    const unsigned char *bytes;
    size_t len;
} RZText;

typedef struct {
    int button;
    int x, y, w, h;
    RZText identifier, label, help;
    bool on;
} RZControl;

static NSString *string(RZText text) {
    return [[NSString alloc] initWithBytes:text.bytes length:text.len encoding:NSUTF8StringEncoding];
}

@class RZExperiments;

@interface RZExperimentButton : UIAccessibilityElement
@property(nonatomic, weak) RZExperiments *owner;
@property(nonatomic) int button;
@end

@interface RZExperiments : NSObject
@property(nonatomic, weak) UIView *view;
@property(nonatomic, copy) NSArray *previous;
@property(nonatomic, copy) NSArray<RZExperimentButton *> *buttons;
@property(nonatomic) int pending;
@end

@implementation RZExperimentButton
- (BOOL)accessibilityActivate {
    RZExperiments *owner = self.owner;
    if (owner.pending || ![owner.buttons containsObject:self]) return NO;
    owner.pending = self.button;
    return YES;
}
@end

@implementation RZExperiments
- (void)show:(const RZControl *)controls count:(size_t)count {
    BOOL changed = count != _buttons.count;
    for (size_t i = 0; !changed && i < count; ++i) {
        changed = _buttons[i].button != controls[i].button;
    }
    UIView *view = _view;
    if (changed) {
        _pending = 0;
        if (!_buttons.count) _previous = view.accessibilityElements;
        NSMutableArray *buttons = [NSMutableArray array];
        for (size_t i = 0; i < count; ++i) {
            RZControl c = controls[i];
            RZExperimentButton *button = [[RZExperimentButton alloc] initWithAccessibilityContainer:view];
            button.owner = self;
            button.button = c.button;
            button.isAccessibilityElement = YES;
            button.accessibilityIdentifier = string(c.identifier);
            button.accessibilityLabel = string(c.label);
            button.accessibilityTraits = UIAccessibilityTraitButton;
            if (c.help.len) {
                button.accessibilityHint = string(c.help);
                if (@available(iOS 17.0, *)) button.accessibilityTraits |= UIAccessibilityTraitToggleButton;
            }
            [buttons addObject:button];
        }
        _buttons = buttons;
    }
    for (size_t i = 0; i < count; ++i) {
        RZControl c = controls[i];
        RZExperimentButton *button = _buttons[i];
        CGRect frame = [view convertRect:CGRectMake(c.x, c.y, c.w, c.h) fromView:view.window];
        if (!CGRectEqualToRect(frame, button.accessibilityFrameInContainerSpace)) {
            button.accessibilityFrameInContainerSpace = frame;
        }
        if (c.help.len) {
            NSString *value;
            if (@available(iOS 17.0, *)) value = c.on ? @"1" : @"0";
            else value = c.on ? @"On" : @"Off";
            if (![value isEqualToString:button.accessibilityValue]) {
                button.accessibilityValue = value;
                if (!changed && button.accessibilityElementIsFocused) {
                    UIAccessibilityPostNotification(UIAccessibilityLayoutChangedNotification, button);
                }
            }
        }
    }
    if (changed) {
        if (count) {
            NSArray *others = _previous ?: view.subviews;
            view.accessibilityElements = [others arrayByAddingObjectsFromArray:_buttons];
        } else {
            view.accessibilityElements = _previous;
            _previous = nil;
        }
        UIAccessibilityPostNotification(UIAccessibilityLayoutChangedNotification, _buttons.firstObject);
    }
}
@end

void *rz_experiments_new(void *window, bool *ipad) {
    UIUserInterfaceIdiom idiom = UIDevice.currentDevice.userInterfaceIdiom;
    *ipad = idiom == UIUserInterfaceIdiomPad;
    if (!window || (!*ipad && idiom != UIUserInterfaceIdiomPhone) ||
        NSProcessInfo.processInfo.isiOSAppOnMac ||
        ![NSBundle.mainBundle URLForResource:@"Settings" withExtension:@"bundle"]) return NULL;
    RZExperiments *owner = [RZExperiments new];
    owner.view = ((__bridge UIWindow *)window).rootViewController.view;
    return (__bridge_retained void *)owner;
}

void rz_experiments_show(void *owner, const RZControl *controls, size_t count) {
    [(__bridge RZExperiments *)owner show:controls count:count];
}

int rz_experiments_take(void *owner) {
    RZExperiments *experiments = (__bridge RZExperiments *)owner;
    int button = experiments.pending;
    experiments.pending = 0;
    return button;
}

void rz_experiments_drop(void *owner) {
    RZExperiments *experiments = CFBridgingRelease(owner);
    [experiments show:NULL count:0];
}

bool rz_experiments_enabled(void) {
    return [NSUserDefaults.standardUserDefaults boolForKey:tapFences];
}

void rz_experiments_save(bool enabled) {
    [NSUserDefaults.standardUserDefaults setBool:enabled forKey:tapFences];
}
