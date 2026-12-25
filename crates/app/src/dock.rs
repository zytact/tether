#![allow(unsafe_code)]

use objc2::rc::Retained;
use objc2::runtime::NSObject;
use objc2::{AllocAnyThread, MainThreadMarker, define_class, msg_send, sel};
use objc2_foundation::{NSAppleEventDescriptor, NSAppleEventManager};

use crate::app::with_app;

const CORE_EVENT_CLASS: u32 = u32::from_be_bytes(*b"aevt");
const REOPEN_APPLICATION: u32 = u32::from_be_bytes(*b"rapp");

define_class!(
    #[unsafe(super(NSObject))]
    #[name = "TetherReopenHandler"]
    struct ReopenHandler;

    impl ReopenHandler {
        #[unsafe(method(handleReopen:withReplyEvent:))]
        fn handle_reopen(&self, _event: Option<&NSAppleEventDescriptor>, _reply: Option<&NSAppleEventDescriptor>) {
            with_app(|app| app.show_window());
        }
    }
);

pub fn open_window_on_click(_main_thread: MainThreadMarker) {
    let handler = ReopenHandler::alloc().set_ivars(());
    let handler: Retained<ReopenHandler> = unsafe { msg_send![super(handler), init] };
    unsafe {
        NSAppleEventManager::sharedAppleEventManager().setEventHandler_andSelector_forEventClass_andEventID(
            &handler,
            sel!(handleReopen:withReplyEvent:),
            CORE_EVENT_CLASS,
            REOPEN_APPLICATION,
        );
    }
    std::mem::forget(handler);
}
