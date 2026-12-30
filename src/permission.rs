use block2::RcBlock;
use objc2::{
    class, msg_send,
    runtime::{AnyObject, Bool},
};
use std::sync::atomic::{AtomicBool, Ordering};
#[link(name = "AVFoundation", kind = "framework")]
extern "C" {
    static AVMediaTypeAudio: *const AnyObject;
}
static PENDING: AtomicBool = AtomicBool::new(false);
pub enum Access {
    Ready,
    Waiting,
    Denied,
}
pub fn microphone() -> Access {
    // AVFoundation copies the completion block. Never block the main run loop.
    unsafe {
        let device = class!(AVCaptureDevice);
        let state: isize = msg_send![device,authorizationStatusForMediaType:AVMediaTypeAudio];
        match state {
            3 => Access::Ready,
            0 => {
                if !PENDING.swap(true, Ordering::SeqCst) {
                    let completion = RcBlock::new(|_: Bool| {
                        PENDING.store(false, Ordering::SeqCst);
                    });
                    let _: () = msg_send![device,requestAccessForMediaType:AVMediaTypeAudio completionHandler:&*completion];
                }
                Access::Waiting
            }
            _ => Access::Denied,
        }
    }
}
