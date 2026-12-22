// Debug-only: render a WKWebView to PNG in-process (WKWebView.takeSnapshot),
// because the agent shell has no Screen Recording permission for `screencapture`.
// Not needed by the product; counted separately in the README.
use block2::RcBlock;
use objc2::runtime::{AnyObject, Bool};
use objc2::{class, msg_send};
use objc2_foundation::NSString;

pub fn snapshot(window: &tauri::WebviewWindow, path: String) {
    let _ = window.with_webview(move |wv| unsafe {
        let wk = wv.inner() as *mut AnyObject;
        let block = RcBlock::new(move |img: *mut AnyObject, _err: *mut AnyObject| {
            if img.is_null() {
                eprintln!("[helm] snapshot failed: {path}");
                return;
            }
            let tiff: *mut AnyObject = msg_send![img, TIFFRepresentation];
            let rep: *mut AnyObject = msg_send![class!(NSBitmapImageRep), imageRepWithData: tiff];
            let props: *mut AnyObject = msg_send![class!(NSDictionary), dictionary];
            // NSBitmapImageFileTypePNG = 4
            let png: *mut AnyObject = msg_send![rep, representationUsingType: 4usize, properties: props];
            let ns = NSString::from_str(&path);
            let ok: Bool = msg_send![png, writeToFile: &*ns, atomically: Bool::YES];
            eprintln!("[helm] snapshot {} -> {path}", ok.as_bool());
        });
        let nil: *mut AnyObject = std::ptr::null_mut();
        let _: () = msg_send![wk, takeSnapshotWithConfiguration: nil, completionHandler: &*block];
    });
}
