use objc2::rc::Retained;
use objc2::{declare_class, msg_send, msg_send_id, mutability, ClassType, DeclaredClass};
use objc2_app_kit::{
    NSAutoresizingMaskOptions, NSResponder, NSView, NSVisualEffectBlendingMode,
    NSVisualEffectState, NSVisualEffectView, NSWindowOrderingMode,
};
use objc2_foundation::{CGFloat, MainThreadMarker, NSObject, NSPoint};

declare_class!(
    /// What `Window::set_blur` puts below the content of a window.
    ///
    /// AppKit's own material, which blurs what is behind the window and tints it. (The even blur
    /// without a tint is private API.)
    #[derive(Debug)]
    pub(super) struct BlurView;

    unsafe impl ClassType for BlurView {
        #[inherits(NSView, NSResponder, NSObject)]
        type Super = NSVisualEffectView;
        type Mutability = mutability::MainThreadOnly;
        const NAME: &'static str = "WinitBlurView";
    }

    impl DeclaredClass for BlurView {}

    unsafe impl BlurView {
        // The mouse, and whatever is dropped, is for the view this one lies in.
        #[method_id(hitTest:)]
        fn hit_test(&self, _point: NSPoint) -> Option<Retained<NSView>> {
            None
        }
    }
);

impl BlurView {
    /// Put a blur below everything else in `view`, the content view of its window.
    pub(super) fn add_to(view: &NSView, mtm: MainThreadMarker) -> Retained<Self> {
        let this: Retained<Self> = unsafe { msg_send_id![mtm.alloc::<Self>(), init] };
        unsafe {
            this.setFrame(view.bounds());
            this.setAutoresizingMask(
                NSAutoresizingMaskOptions::NSViewWidthSizable
                    | NSAutoresizingMaskOptions::NSViewHeightSizable,
            );
            this.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
            // The window is blurred when it is not the active one, too.
            this.setState(NSVisualEffectState::Active);
            view.addSubview_positioned_relativeTo(&this, NSWindowOrderingMode::NSWindowBelow, None);
        }

        // Being the lowest of the subviews is not enough: a renderer such as wgpu puts a layer of
        // its own into that of `view`, and the layer of a view added later is above it.
        this.setWantsLayer(true);
        let layer: Option<Retained<NSObject>> = unsafe { msg_send_id![&this, layer] };
        if let Some(layer) = layer {
            let _: () = unsafe { msg_send![&layer, setZPosition: -1.0 as CGFloat] };
        }

        this
    }
}
