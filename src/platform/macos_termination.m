#import <AppKit/AppKit.h>

// AppKit can exit the process without returning from the Slint event loop.
static id observer;
void nano_watch_termination(void (*callback)(void)) {
    NSNotificationCenter *center = NSNotificationCenter.defaultCenter;
    if (observer) {
        [center removeObserver:observer];
        observer = nil;
    }
    if (callback) {
        observer = [center addObserverForName:NSApplicationWillTerminateNotification
                                      object:NSApp queue:nil
                                  usingBlock:^(NSNotification *note) {
            (void)note;
            if (NSThread.isMainThread) callback();
        }];
    }
}
