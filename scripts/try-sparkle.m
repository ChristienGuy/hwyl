// Starts the Sparkle inside a finished app, as the app will, without opening the app. Sparkle checks
// its own files, the app's settings and the public key then. Shows nothing, asks nobody and sends
// nothing: that comes a moment after starting, and this has ended by then.
//
// Can't show that macOS lets the app itself load Sparkle: this tool may load anything.
//
// usage: try-sparkle <app>
#import <Foundation/Foundation.h>
#include <dlfcn.h>

@interface NSObject (SPUUpdater)
- (instancetype)initWithHostBundle:(NSBundle *)host
                 applicationBundle:(NSBundle *)app
                        userDriver:(id)driver
                          delegate:(id)delegate;
- (BOOL)startUpdater:(NSError **)error;
@end

static int fail(NSString *message) {
    fprintf(stderr, "Hwyl couldn't update itself: %s\n", message.UTF8String);
    return 1;
}

int main(int argc, char **argv) {
    @autoreleasepool {
        if (argc != 2) return fail(@"usage: try-sparkle <app>");
        NSBundle *app = [NSBundle bundleWithPath:@(argv[1])];
        NSString *path = [app.privateFrameworksPath stringByAppendingPathComponent:@"Sparkle.framework"];
        NSBundle *sparkle = path ? [NSBundle bundleWithPath:path] : nil;
        NSError *error = nil;
        if (![sparkle loadAndReturnError:&error]) return fail(error.description ?: @"no Sparkle.framework");
        // By name, in crates/platform/src/updater/sparkle.rs.
        NSString *binary = sparkle.executablePath;
        void *library = dlopen(binary.fileSystemRepresentation, RTLD_LAZY | RTLD_NOLOAD);
        if (!library || !dlsym(library, "SPUSystemNeedsAuthorizationAccessForBundlePath")) {
            return fail(@"no SPUSystemNeedsAuthorizationAccessForBundlePath");
        }
        if (!NSClassFromString(@"SUUpdatePermissionResponse")) return fail(@"no SUUpdatePermissionResponse");
        id updater = [[NSClassFromString(@"SPUUpdater") alloc] initWithHostBundle:app
                                                                applicationBundle:app
                                                                       userDriver:[NSObject new]
                                                                         delegate:nil];
        if (!updater) return fail(@"no SPUUpdater");
        if (![updater startUpdater:&error]) return fail(error.localizedDescription);
        // Not a normal exit: nothing Sparkle has planned gets to run.
        _exit(0);
    }
}
