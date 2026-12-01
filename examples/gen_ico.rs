use image::{ImageBuffer, Rgba, ImageFormat, DynamicImage};
use std::io::Cursor;
use std::fs::File;
use std::io::Write;

fn main() {
    // Load the PNG
    let png_data = std::fs::read("assets/icon.png").unwrap();
    let img = image::load_from_memory(&png_data).unwrap();
    
    // Create multiple sizes for ICO
    let sizes = [16, 32, 48, 64, 128, 256];
    let mut icon_dir = Vec::new();
    let mut icon_data = Vec::new();
    
    // ICO header (6 bytes)
    icon_dir.extend_from_slice(&[0, 0]);           // Reserved
    icon_dir.extend_from_slice(&[1, 0]);           // Type: 1 = ICO
    icon_dir.extend_from_slice(&(sizes.len() as u16).to_le_bytes()); // Count
    
    let mut offset = 6 + sizes.len() * 16; // Header + directory entries
    
    for &size in &sizes {
        let resized = img.resize_exact(size, size, image::imageops::FilterType::Lanczos3);
        let rgba = resized.to_rgba8();
        
        let mut png_buf = Vec::new();
        resized.write_to(&mut Cursor::new(&mut png_buf), ImageFormat::Png).unwrap();
        
        // Directory entry (16 bytes)
        icon_dir.push(size as u8);              // Width
        icon_dir.push(size as u8);              // Height
        icon_dir.push(0);                       // Color count (0 = no palette)
        icon_dir.push(0);                       // Reserved
        icon_dir.extend_from_slice(&[1, 0]);    // Color planes
        icon_dir.extend_from_slice(&[32, 0]);   // Bits per pixel
        icon_dir.extend_from_slice(&(png_buf.len() as u32).to_le_bytes()); // Size in bytes
        icon_dir.extend_from_slice(&(offset as u32).to_le_bytes());         // Offset
        
        offset += png_buf.len();
        icon_data.extend_from_slice(&png_buf);
    }
    
    let mut file = File::create("assets/icon.ico").unwrap();
    file.write_all(&icon_dir).unwrap();
    file.write_all(&icon_data).unwrap();
    
    println!("ICO saved to assets/icon.ico");
}
