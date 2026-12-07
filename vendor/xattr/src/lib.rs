// GPUI's zed-async-tar needs xattr 0.2, whose libc::ENOATTR use breaks; forward to a newer one.
pub use xattr_current::*;
