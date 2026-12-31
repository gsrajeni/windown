#[cfg(target_os = "macos")]
mod imp {
    use std::ffi::c_void;
    use std::path::PathBuf;
    use std::sync::{Mutex, OnceLock};

    use objc2::ffi::{class_addMethod, object_getClass};
    use objc2::rc::Retained;
    use objc2::runtime::{AnyClass, AnyObject, Imp, Sel};
    use objc2::{AnyThread, define_class, msg_send, sel};
    use objc2_foundation::{
        NSAppleEventDescriptor, NSAppleEventManager, NSArray, NSNotification,
        NSNotificationCenter, NSObject, NSObjectProtocol, NSString, NSURL,
    };

    use crate::cli::{OpenTarget, parse_url_scheme};

    const K_CORE_EVENT_CLASS: u32 = u32::from_be_bytes(*b"aevt");
    const K_AE_OPEN_DOCUMENTS: u32 = u32::from_be_bytes(*b"odoc");
    const K_INTERNET_EVENT_CLASS: u32 = u32::from_be_bytes(*b"GURL");
    const K_AE_GET_URL: u32 = u32::from_be_bytes(*b"GURL");
    const KEY_DIRECT_OBJECT: u32 = u32::from_be_bytes(*b"----");
    const TYPE_FILE_URL: u32 = u32::from_be_bytes(*b"furl");

    static PENDING_TARGETS: OnceLock<Mutex<Vec<OpenTarget>>> = OnceLock::new();
    static EGUI_CTX: OnceLock<Mutex<Option<egui::Context>>> = OnceLock::new();
    static HANDLER: OnceLock<usize> = OnceLock::new();
    static WILL_FINISH_OBSERVED: OnceLock<()> = OnceLock::new();

    fn pending_queue() -> &'static Mutex<Vec<OpenTarget>> {
        PENDING_TARGETS.get_or_init(|| Mutex::new(Vec::new()))
    }

    fn ctx_slot() -> &'static Mutex<Option<egui::Context>> {
        EGUI_CTX.get_or_init(|| Mutex::new(None))
    }

    fn push_target(target: OpenTarget) {
        if let Ok(mut queue) = pending_queue().lock()
            && !queue.iter().any(|existing| existing == &target)
        {
            queue.push(target);
        }
        if let Ok(guard) = ctx_slot().lock()
            && let Some(ctx) = guard.as_ref()
        {
            ctx.request_repaint();
        }
    }

    fn push_nsurl(url: &NSURL) {
        if url.isFileURL() {
            if let Some(path_ns) = url.path() {
                let path_str = path_ns.to_string();
                if !path_str.is_empty() {
                    push_target(OpenTarget {
                        path: PathBuf::from(path_str),
                        line: None,
                        column: None,
                    });
                }
            }
        } else if let Some(abs) = url.absoluteString() {
            let raw = abs.to_string();
            if let Some(target) = parse_url_scheme(&raw) {
                push_target(target);
            }
        }
    }

    fn extract_file_path(desc: &NSAppleEventDescriptor) -> Option<PathBuf> {
        let url = desc.fileURLValue().or_else(|| {
            let coerced: Option<Retained<NSAppleEventDescriptor>> =
                unsafe { msg_send![desc, coerceToDescriptorType: TYPE_FILE_URL] };
            coerced.and_then(|c| c.fileURLValue())
        })?;
        let path_ns = url.path()?;
        let path_str = path_ns.to_string();
        if path_str.is_empty() {
            None
        } else {
            Some(PathBuf::from(path_str))
        }
    }

    fn param_descriptor(
        event: &NSAppleEventDescriptor,
        keyword: u32,
    ) -> Option<Retained<NSAppleEventDescriptor>> {
        unsafe { msg_send![event, paramDescriptorForKeyword: keyword] }
    }

    /// `-[WinitApplicationDelegate application:openURLs:]` dynamically attached to winit's
    /// NSApplicationDelegate so AppKit's cold-launch and warm-launch open events work natively.
    unsafe extern "C" fn app_delegate_open_urls(
        _this: *mut AnyObject,
        _cmd: Sel,
        _application: *mut AnyObject,
        urls: *mut NSArray<NSURL>,
    ) {
        if urls.is_null() {
            return;
        }
        let urls = unsafe { &*urls };
        let count = urls.count();
        for i in 0..count {
            let url = urls.objectAtIndex(i);
            push_nsurl(&url);
        }
    }

    fn attach_open_urls_to_app_delegate() {
        let Some(ns_app_cls) = AnyClass::get(c"NSApplication") else {
            return;
        };
        unsafe {
            let app: *mut AnyObject = msg_send![ns_app_cls, sharedApplication];
            if app.is_null() {
                return;
            }
            let delegate: *mut AnyObject = msg_send![app, delegate];
            if delegate.is_null() {
                return;
            }
            let delegate_cls = object_getClass(delegate as *const c_void as *const _);
            if delegate_cls.is_null() {
                return;
            }
            let imp: Imp = std::mem::transmute(
                app_delegate_open_urls
                    as unsafe extern "C" fn(
                        *mut AnyObject,
                        Sel,
                        *mut AnyObject,
                        *mut NSArray<NSURL>,
                    ),
            );
            // Type encoding: void return, self (@), _cmd (:), NSApplication* (@), NSArray<NSURL*>* (@)
            let _ = class_addMethod(
                delegate_cls as *mut _,
                sel!(application:openURLs:),
                imp,
                c"v@:@@".as_ptr(),
            );
        }
    }

    define_class!(
        #[unsafe(super(NSObject))]
        #[name = "WinDownAppleEventHandler"]
        struct WinDownAppleEventHandler;

        unsafe impl NSObjectProtocol for WinDownAppleEventHandler {}

        impl WinDownAppleEventHandler {
            #[unsafe(method(applicationWillFinishLaunching:))]
            fn will_finish_launching(&self, _notification: &NSNotification) {
                // AppKit has created winit's NSApplicationDelegate and is about to process
                // launch Apple Events (`kAEOpenDocuments` / `GURL`). Hook both the delegate
                // and `NSAppleEventManager` right before launch events are dispatched.
                attach_open_urls_to_app_delegate();
                register_apple_event_handlers(self);
            }

            #[unsafe(method(handleOpenDocumentsEvent:withReplyEvent:))]
            fn handle_open_documents(
                &self,
                event: &NSAppleEventDescriptor,
                _reply: &NSAppleEventDescriptor,
            ) {
                let Some(direct_obj) = param_descriptor(event, KEY_DIRECT_OBJECT) else {
                    return;
                };

                let count = direct_obj.numberOfItems();
                if count > 0 {
                    // Apple Event descriptor lists are 1-indexed.
                    for idx in 1..=count {
                        if let Some(item) = direct_obj.descriptorAtIndex(idx)
                            && let Some(path) = extract_file_path(&item)
                        {
                            push_target(OpenTarget {
                                path,
                                line: None,
                                column: None,
                            });
                        }
                    }
                } else if let Some(path) = extract_file_path(&direct_obj) {
                    push_target(OpenTarget {
                        path,
                        line: None,
                        column: None,
                    });
                }
            }

            #[unsafe(method(handleGetURLEvent:withReplyEvent:))]
            fn handle_get_url(
                &self,
                event: &NSAppleEventDescriptor,
                _reply: &NSAppleEventDescriptor,
            ) {
                let Some(direct_obj) = param_descriptor(event, KEY_DIRECT_OBJECT) else {
                    return;
                };
                if let Some(raw_ns) = direct_obj.stringValue() {
                    let raw = raw_ns.to_string();
                    if let Some(target) = parse_url_scheme(&raw) {
                        push_target(target);
                    }
                }
            }
        }
    );

    impl WinDownAppleEventHandler {
        fn new() -> Retained<Self> {
            unsafe { msg_send![Self::alloc(), init] }
        }
    }

    fn shared_handler() -> &'static WinDownAppleEventHandler {
        let handler_ptr = *HANDLER.get_or_init(|| {
            let handler = WinDownAppleEventHandler::new();
            Retained::into_raw(handler) as usize
        });
        unsafe { &*(handler_ptr as *const WinDownAppleEventHandler) }
    }

    fn register_apple_event_handlers(handler: &WinDownAppleEventHandler) {
        let manager = NSAppleEventManager::sharedAppleEventManager();
        unsafe {
            let _: () = msg_send![
                &*manager,
                setEventHandler: handler,
                andSelector: sel!(handleOpenDocumentsEvent:withReplyEvent:),
                forEventClass: K_CORE_EVENT_CLASS,
                andEventID: K_AE_OPEN_DOCUMENTS
            ];
            let _: () = msg_send![
                &*manager,
                setEventHandler: handler,
                andSelector: sel!(handleGetURLEvent:withReplyEvent:),
                forEventClass: K_INTERNET_EVENT_CLASS,
                andEventID: K_AE_GET_URL
            ];
        }
    }

    /// Install (or re-install) macOS open-document / URL handlers for Finder "Open With",
    /// double-click, Dock drop (`kAEOpenDocuments` + `application:openURLs:`), and
    /// `x-windown://` / `x-macdown://` URLs.
    pub fn install_handlers() {
        let handler = shared_handler();
        attach_open_urls_to_app_delegate();
        register_apple_event_handlers(handler);

        WILL_FINISH_OBSERVED.get_or_init(|| {
            let center = NSNotificationCenter::defaultCenter();
            let notif_name = NSString::from_str("NSApplicationWillFinishLaunchingNotification");
            unsafe {
                center.addObserver_selector_name_object(
                    handler,
                    sel!(applicationWillFinishLaunching:),
                    Some(&notif_name),
                    None,
                );
            }
        });
    }

    pub fn set_egui_context(ctx: egui::Context) {
        if let Ok(mut guard) = ctx_slot().lock() {
            *guard = Some(ctx);
        }
    }

    pub fn drain_pending_targets() -> Vec<OpenTarget> {
        match pending_queue().lock() {
            Ok(mut queue) => std::mem::take(&mut *queue),
            Err(_) => Vec::new(),
        }
    }
}

#[cfg(not(target_os = "macos"))]
mod imp {
    use crate::cli::OpenTarget;

    pub fn install_handlers() {}

    pub fn set_egui_context(_ctx: egui::Context) {}

    pub fn drain_pending_targets() -> Vec<OpenTarget> {
        Vec::new()
    }
}

pub use imp::{drain_pending_targets, install_handlers, set_egui_context};
