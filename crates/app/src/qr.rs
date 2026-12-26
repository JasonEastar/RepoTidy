//! QR code for opening a LAN URL on a phone, rendered by Core Image.

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{AnyThread, MainThreadMarker};
use objc2_app_kit::{NSAlert, NSApplication, NSCIImageRep, NSImage, NSImageView};
use objc2_core_foundation::CGAffineTransform;
use objc2_core_image::CIFilter;
use objc2_foundation::{NSData, NSObjectNSKeyValueCoding, NSPoint, NSRect, NSSize, NSString};

use crate::strings;

/// Each QR module becomes this many pixels, so edges stay crisp.
const SCALE: f64 = 8.0;
const VIEW_SIZE: f64 = 220.0;

/// Modal alert showing `url` as a QR code.
pub fn show(mtm: MainThreadMarker, url: &str) {
    NSApplication::sharedApplication(mtm).activate();
    let alert = NSAlert::new(mtm);
    alert.setMessageText(&NSString::from_str(url));
    alert.setInformativeText(&NSString::from_str(strings::QR_BODY));
    alert.addButtonWithTitle(&NSString::from_str(strings::OK));
    if let Some(image) = image(url) {
        let view = NSImageView::imageViewWithImage(&image, mtm);
        view.setFrame(NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(VIEW_SIZE, VIEW_SIZE)));
        alert.setAccessoryView(Some(&view));
    }
    alert.runModal();
}

fn image(text: &str) -> Option<Retained<NSImage>> {
    // SAFETY: CIQRCodeGenerator is a built-in filter; its inputMessage takes
    // NSData and inputCorrectionLevel an NSString, set through KVC as documented.
    let code = unsafe {
        let filter = CIFilter::filterWithName(&NSString::from_str("CIQRCodeGenerator"))?;
        let message: &AnyObject = &NSData::with_bytes(text.as_bytes());
        filter.setValue_forKey(Some(message), &NSString::from_str("inputMessage"));
        let level: &AnyObject = &NSString::from_str("M");
        filter.setValue_forKey(Some(level), &NSString::from_str("inputCorrectionLevel"));
        filter.outputImage()?
    };
    let scale = CGAffineTransform { a: SCALE, b: 0.0, c: 0.0, d: SCALE, tx: 0.0, ty: 0.0 };
    // SAFETY: a plain scale transform on a valid image.
    let scaled = unsafe { code.imageByApplyingTransform(scale) };
    let rep = NSCIImageRep::imageRepWithCIImage(&scaled);
    let image = NSImage::initWithSize(NSImage::alloc(), rep.size());
    image.addRepresentation(&rep);
    Some(image)
}
