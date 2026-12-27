#import <UIKit/UIKit.h>
#include <stdbool.h>

static NSString *const tapFences = @"TapToBuildExhibitFences";

@interface RZExperiments : NSObject {
    __weak UIWindow *_window;
    UIButton *_entry;
    UIView *_panel;
    UILabel *_title;
    UIButton *_done;
    UIView *_divider;
    UIControl *_row;
    UILabel *_label;
    UISwitch *_toggle;
    UILabel *_help;
@public
    bool enabled;
}
@end

static void style(UIView *view, CGFloat radius, CGFloat opacity) {
    view.backgroundColor = [UIColor colorWithRed:0.078 green:0.133 blue:0.106 alpha:opacity];
    view.layer.cornerRadius = radius;
    view.layer.borderWidth = 1;
    view.layer.borderColor = [UIColor colorWithWhite:1 alpha:0.22].CGColor;
}

static UILabel *label(NSString *text, CGFloat size, UIFontWeight weight) {
    UILabel *label = [UILabel new];
    label.text = text;
    label.font = [UIFont systemFontOfSize:size weight:weight];
    label.textColor = UIColor.whiteColor;
    label.adjustsFontSizeToFitWidth = YES;
    label.minimumScaleFactor = 0.75;
    return label;
}

@implementation RZExperiments
- (instancetype)initWithWindow:(UIWindow *)window {
    self = [super init];
    if (!self) return nil;
    _window = window;
    UIColor *gold = [UIColor colorWithRed:1 green:0.855 blue:0.333 alpha:1];
    UIButtonConfiguration *config = [UIButtonConfiguration plainButtonConfiguration];
    config.title = @"Experiments";
    config.baseForegroundColor = UIColor.whiteColor;
    UIImage *flask = [UIImage systemImageNamed:@"flask"] ?: [UIImage systemImageNamed:@"testtube.2"];
    config.image = [flask imageWithTintColor:gold renderingMode:UIImageRenderingModeAlwaysOriginal];
    config.imagePadding = 7;
    _entry = [UIButton buttonWithConfiguration:config primaryAction:nil];
    [_entry addTarget:self action:@selector(open) forControlEvents:UIControlEventTouchUpInside];
    style(_entry, 22, 0.86);

    _panel = [UIView new];
    style(_panel, 22, 0.94);
    _panel.hidden = YES;
    _title = label(@"Experiments", 20, UIFontWeightBold);
    _title.accessibilityTraits |= UIAccessibilityTraitHeader;
    [_panel addSubview:_title];
    _done = [UIButton buttonWithType:UIButtonTypeSystem];
    [_done setTitle:@"Done" forState:UIControlStateNormal];
    _done.tintColor = gold;
    _done.titleLabel.font = [UIFont systemFontOfSize:16 weight:UIFontWeightSemibold];
    [_done addTarget:self action:@selector(close) forControlEvents:UIControlEventTouchUpInside];
    [_panel addSubview:_done];
    _divider = [UIView new];
    _divider.backgroundColor = [UIColor colorWithWhite:1 alpha:0.2];
    [_panel addSubview:_divider];
    _row = [UIControl new];
    _row.isAccessibilityElement = NO;
    [_row addTarget:self action:@selector(toggleRow) forControlEvents:UIControlEventTouchUpInside];
    [_panel addSubview:_row];
    _label = label(@"Tap to Build Exhibit Fences", 16, UIFontWeightSemibold);
    _label.isAccessibilityElement = NO;
    [_row addSubview:_label];
    _toggle = [UISwitch new];
    _toggle.accessibilityLabel = _label.text;
    [_toggle addTarget:self action:@selector(save) forControlEvents:UIControlEventValueChanged];
    [_row addSubview:_toggle];
    _help = label(@"Tap each corner to plan a fence.\nCheck the price before you build.", 15, UIFontWeightRegular);
    _help.textColor = [UIColor colorWithWhite:0.86 alpha:1];
    _help.numberOfLines = 2;
    [_panel addSubview:_help];
    _panel.accessibilityElements = @[_title, _done, _toggle, _help];
    [self refresh:nil];
    [NSNotificationCenter.defaultCenter addObserver:self selector:@selector(refresh:)
        name:UIApplicationDidBecomeActiveNotification object:nil];
    return self;
}

- (void)refresh:(NSNotification *)notification {
    enabled = [NSUserDefaults.standardUserDefaults boolForKey:tapFences];
    _toggle.on = enabled;
}

- (void)save {
    enabled = _toggle.on;
    [NSUserDefaults.standardUserDefaults setBool:enabled forKey:tapFences];
}

- (void)toggleRow {
    [_toggle setOn:!_toggle.on animated:YES];
    [self save];
}

- (void)open {
    _panel.hidden = NO;
    UIAccessibilityPostNotification(UIAccessibilityLayoutChangedNotification, _toggle);
}

- (void)close {
    _panel.hidden = YES;
    UIAccessibilityPostNotification(UIAccessibilityLayoutChangedNotification, _entry);
}

- (void)showInRect:(CGRect)game {
    if (CGRectIsEmpty(game)) {
        _panel.hidden = YES;
        [_panel removeFromSuperview];
        [_entry removeFromSuperview];
        return;
    }
    if (!_entry.superview) {
        [_window addSubview:_entry];
        [_window addSubview:_panel];
    }
    CGFloat right = CGRectGetMaxX(game) - round(game.size.width * 0.03);
    CGFloat top = CGRectGetMinY(game) + round(game.size.height * 0.086);
    CGFloat width = MIN(380, floor(game.size.width * 0.68));
    CGFloat y = MAX(top + 54, CGRectGetMinY(game) + round(game.size.height * 0.25));
    _entry.frame = CGRectMake(right - 164, top, 164, 44);
    _panel.frame = CGRectMake(right - width, y, width, 154);
    _title.frame = CGRectMake(16, 4, width - 96, 46);
    _done.frame = CGRectMake(width - 72, 4, 64, 46);
    _divider.frame = CGRectMake(16, 50, width - 32, 1);
    _row.frame = CGRectMake(16, 51, width - 32, 48);
    [_toggle sizeToFit];
    _toggle.center = CGPointMake(_row.bounds.size.width - _toggle.bounds.size.width / 2, 24);
    _label.frame = CGRectMake(0, 0, CGRectGetMinX(_toggle.frame) - 8, 48);
    _help.frame = CGRectMake(16, 99, width - 32, 40);
}

- (void)dealloc {
    [_panel removeFromSuperview];
    [_entry removeFromSuperview];
}
@end

void *rz_experiments_new(void *window, bool *ipad) {
    UIUserInterfaceIdiom idiom = UIDevice.currentDevice.userInterfaceIdiom;
    if (!window || (idiom != UIUserInterfaceIdiomPhone && idiom != UIUserInterfaceIdiomPad) ||
        NSProcessInfo.processInfo.isiOSAppOnMac ||
        ![NSBundle.mainBundle URLForResource:@"Settings" withExtension:@"bundle"]) {
        return NULL;
    }
    *ipad = idiom == UIUserInterfaceIdiomPad;
    return (__bridge_retained void *)[[RZExperiments alloc] initWithWindow:(__bridge UIWindow *)window];
}

bool rz_experiments_enabled(void *overlay) {
    return ((__bridge RZExperiments *)overlay)->enabled;
}

void rz_experiments_show(void *overlay, int x, int y, int w, int h) {
    [(__bridge RZExperiments *)overlay showInRect:CGRectMake(x, y, w, h)];
}

void rz_experiments_drop(void *overlay) {
    (void)CFBridgingRelease(overlay);
}
