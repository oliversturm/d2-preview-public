//! Platform-specific clipboard support for vector images
//!
//! This module provides clipboard functionality with proper MIME types/UTIs
//! for vector image formats (SVG, PDF) that `arboard` doesn't support.
//!
//! - macOS: Uses NSPasteboard with PDF (primary) and SVG UTIs
//! - Linux: Uses X11/Wayland with configured vector format (PDF or SVG)
//! - Windows: Uses Win32 clipboard with image/svg+xml MIME type

use crate::config::VectorFormat;
use anyhow::Result;
use std::path::Path;

/// Copy vector image data to the clipboard
///
/// On macOS: Copies PDF as primary format, with SVG as secondary (multi-format)
/// On Linux/Windows: Copies using the configured vector format (single format)
///
/// The `format` parameter controls which format to use on Linux/Windows.
/// On macOS, both formats are always provided when PDF data is available.
///
/// Returns Ok(()) on success, or an error describing what went wrong.
pub fn copy_vector_image(
    svg_path: &Path,
    pdf_data: Option<&[u8]>,
    format: VectorFormat,
) -> Result<()> {
    #[cfg(target_os = "macos")]
    {
        let _ = format; // macOS always uses both formats
        macos::copy_vector_image(svg_path, pdf_data)
    }

    #[cfg(target_os = "linux")]
    {
        linux::copy_vector_image(svg_path, pdf_data, format)
    }

    #[cfg(target_os = "windows")]
    {
        let _ = (pdf_data, format); // Windows only supports SVG currently
        windows::copy_vector_image(svg_path)
    }

    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    {
        let _ = (svg_path, pdf_data, format);
        anyhow::bail!("Vector clipboard not supported on this platform")
    }
}

// =============================================================================
// macOS implementation using NSPasteboard
// =============================================================================

#[cfg(target_os = "macos")]
mod macos {
    use anyhow::{Context, Result};
    use std::ffi::c_void;
    use std::path::Path;

    pub fn copy_vector_image(svg_path: &Path, pdf_data: Option<&[u8]>) -> Result<()> {
        use objc2::rc::Retained;
        use objc2::runtime::AnyObject;
        use objc2::{class, msg_send};
        use objc2_foundation::{NSData, NSString};

        // Get the general pasteboard
        let pasteboard: Retained<AnyObject> =
            unsafe { msg_send![class!(NSPasteboard), generalPasteboard] };

        // Clear the pasteboard
        let _: i64 = unsafe { msg_send![&pasteboard, clearContents] };

        // Prepare types array - we'll add PDF, SVG, and plain text UTIs
        let mut types_added = 0;

        // Add PDF if available (primary format for macOS)
        if let Some(pdf_data) = pdf_data {
            let ns_data: Retained<NSData> = unsafe {
                msg_send![
                    class!(NSData),
                    dataWithBytes: pdf_data.as_ptr() as *const c_void,
                    length: pdf_data.len()
                ]
            };

            let pdf_type = NSString::from_str("com.adobe.pdf");
            let success: bool =
                unsafe { msg_send![&pasteboard, setData: &*ns_data, forType: &*pdf_type] };
            if success {
                types_added += 1;
            }
        }

        // Add SVG content
        let svg_content = std::fs::read_to_string(svg_path)
            .with_context(|| format!("Failed to read SVG: {:?}", svg_path))?;

        // Add as public.svg-image UTI
        {
            let svg_data = svg_content.as_bytes();
            let ns_data: Retained<NSData> = unsafe {
                msg_send![
                    class!(NSData),
                    dataWithBytes: svg_data.as_ptr() as *const c_void,
                    length: svg_data.len()
                ]
            };

            let svg_type = NSString::from_str("public.svg-image");
            let success: bool =
                unsafe { msg_send![&pasteboard, setData: &*ns_data, forType: &*svg_type] };
            if success {
                types_added += 1;
            }
        }

        // Also add as plain text (useful fallback)
        {
            let ns_string = NSString::from_str(&svg_content);
            let text_type = NSString::from_str("public.utf8-plain-text");
            let success: bool =
                unsafe { msg_send![&pasteboard, setString: &*ns_string, forType: &*text_type] };
            if success {
                types_added += 1;
            }
        }

        if types_added > 0 {
            Ok(())
        } else {
            anyhow::bail!("Failed to copy any format to clipboard")
        }
    }
}

// =============================================================================
// Linux implementation using X11 clipboard
// =============================================================================

#[cfg(target_os = "linux")]
mod linux {
    use crate::config::VectorFormat;
    use anyhow::{Context, Result};
    use std::path::Path;

    pub fn copy_vector_image(
        svg_path: &Path,
        pdf_data: Option<&[u8]>,
        format: VectorFormat,
    ) -> Result<()> {
        match format {
            VectorFormat::Pdf => {
                // Copy PDF data if available
                let data = pdf_data.ok_or_else(|| anyhow::anyhow!("PDF data not available"))?;
                if try_wayland_copy_binary(data, "application/pdf").is_ok() {
                    return Ok(());
                }
                if try_x11_copy_binary(data, "application/pdf").is_ok() {
                    return Ok(());
                }
                anyhow::bail!(
                    "Failed to copy PDF to clipboard. Ensure wl-copy (Wayland) or xclip (X11) is installed."
                )
            }
            VectorFormat::Svg => {
                // Copy SVG content
                let svg_content = std::fs::read_to_string(svg_path)
                    .with_context(|| format!("Failed to read SVG: {:?}", svg_path))?;

                if try_wayland_copy_text(&svg_content, "image/svg+xml").is_ok() {
                    return Ok(());
                }
                if try_x11_copy_text(&svg_content, "image/svg+xml").is_ok() {
                    return Ok(());
                }
                anyhow::bail!(
                    "Failed to copy SVG to clipboard. Ensure wl-copy (Wayland) or xclip (X11) is installed."
                )
            }
        }
    }

    fn try_wayland_copy_text(content: &str, mime_type: &str) -> Result<()> {
        use std::io::Write;
        use std::process::{Command, Stdio};

        let mut child = Command::new("wl-copy")
            .arg("--type")
            .arg(mime_type)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;

        if let Some(ref mut stdin) = child.stdin {
            stdin.write_all(content.as_bytes())?;
        }

        let status = child.wait()?;
        if status.success() {
            Ok(())
        } else {
            anyhow::bail!("wl-copy failed")
        }
    }

    fn try_wayland_copy_binary(data: &[u8], mime_type: &str) -> Result<()> {
        use std::io::Write;
        use std::process::{Command, Stdio};

        let mut child = Command::new("wl-copy")
            .arg("--type")
            .arg(mime_type)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;

        if let Some(ref mut stdin) = child.stdin {
            stdin.write_all(data)?;
        }

        let status = child.wait()?;
        if status.success() {
            Ok(())
        } else {
            anyhow::bail!("wl-copy failed")
        }
    }

    fn try_x11_copy_text(content: &str, mime_type: &str) -> Result<()> {
        use std::io::Write;
        use std::process::{Command, Stdio};

        let mut child = Command::new("xclip")
            .arg("-selection")
            .arg("clipboard")
            .arg("-t")
            .arg(mime_type)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;

        if let Some(ref mut stdin) = child.stdin {
            stdin.write_all(content.as_bytes())?;
        }

        let status = child.wait()?;
        if status.success() {
            Ok(())
        } else {
            anyhow::bail!("xclip failed")
        }
    }

    fn try_x11_copy_binary(data: &[u8], mime_type: &str) -> Result<()> {
        use std::io::Write;
        use std::process::{Command, Stdio};

        let mut child = Command::new("xclip")
            .arg("-selection")
            .arg("clipboard")
            .arg("-t")
            .arg(mime_type)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;

        if let Some(ref mut stdin) = child.stdin {
            stdin.write_all(data)?;
        }

        let status = child.wait()?;
        if status.success() {
            Ok(())
        } else {
            anyhow::bail!("xclip failed")
        }
    }
}

// =============================================================================
// Windows implementation using Win32 clipboard
// =============================================================================

#[cfg(target_os = "windows")]
mod windows {
    use anyhow::{Context, Result};
    use std::path::Path;

    pub fn copy_vector_image(svg_path: &Path) -> Result<()> {
        let svg_content = std::fs::read_to_string(svg_path)
            .with_context(|| format!("Failed to read SVG: {:?}", svg_path))?;

        // Windows clipboard with custom format
        // Register a custom clipboard format for SVG
        use std::ffi::CString;
        use std::ptr;

        unsafe {
            // Open clipboard
            if OpenClipboard(ptr::null_mut()) == 0 {
                anyhow::bail!("Failed to open clipboard");
            }

            // Clear clipboard
            EmptyClipboard();

            // Register SVG format
            let format_name = CString::new("image/svg+xml").unwrap();
            let svg_format = RegisterClipboardFormatA(format_name.as_ptr());

            if svg_format == 0 {
                CloseClipboard();
                anyhow::bail!("Failed to register clipboard format");
            }

            // Allocate global memory for the SVG data
            let svg_bytes = svg_content.as_bytes();
            let h_mem = GlobalAlloc(GMEM_MOVEABLE, svg_bytes.len() + 1);

            if h_mem.is_null() {
                CloseClipboard();
                anyhow::bail!("Failed to allocate clipboard memory");
            }

            // Copy data to global memory
            let mem_ptr = GlobalLock(h_mem) as *mut u8;
            if mem_ptr.is_null() {
                GlobalFree(h_mem);
                CloseClipboard();
                anyhow::bail!("Failed to lock clipboard memory");
            }

            ptr::copy_nonoverlapping(svg_bytes.as_ptr(), mem_ptr, svg_bytes.len());
            *mem_ptr.add(svg_bytes.len()) = 0; // Null terminate

            GlobalUnlock(h_mem);

            // Set clipboard data
            if SetClipboardData(svg_format, h_mem).is_null() {
                GlobalFree(h_mem);
                CloseClipboard();
                anyhow::bail!("Failed to set clipboard data");
            }

            // Also set as CF_TEXT for fallback
            let h_text = GlobalAlloc(GMEM_MOVEABLE, svg_bytes.len() + 1);
            if !h_text.is_null() {
                let text_ptr = GlobalLock(h_text) as *mut u8;
                if !text_ptr.is_null() {
                    ptr::copy_nonoverlapping(svg_bytes.as_ptr(), text_ptr, svg_bytes.len());
                    *text_ptr.add(svg_bytes.len()) = 0;
                    GlobalUnlock(h_text);
                    SetClipboardData(CF_TEXT, h_text);
                }
            }

            CloseClipboard();
        }

        Ok(())
    }

    // Windows API bindings
    const CF_TEXT: u32 = 1;
    const GMEM_MOVEABLE: u32 = 0x0002;

    #[link(name = "user32")]
    unsafe extern "system" {
        fn OpenClipboard(hWnd: *mut std::ffi::c_void) -> i32;
        fn CloseClipboard() -> i32;
        fn EmptyClipboard() -> i32;
        fn SetClipboardData(uFormat: u32, hMem: *mut std::ffi::c_void) -> *mut std::ffi::c_void;
        fn RegisterClipboardFormatA(lpszFormat: *const i8) -> u32;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GlobalAlloc(uFlags: u32, dwBytes: usize) -> *mut std::ffi::c_void;
        fn GlobalFree(hMem: *mut std::ffi::c_void) -> *mut std::ffi::c_void;
        fn GlobalLock(hMem: *mut std::ffi::c_void) -> *mut std::ffi::c_void;
        fn GlobalUnlock(hMem: *mut std::ffi::c_void) -> i32;
    }
}
