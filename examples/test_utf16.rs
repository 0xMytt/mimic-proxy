fn main() {
    let emoji = "😀";
    let codepoint = emoji.chars().next().unwrap() as u32;
    println!("Emoji codepoint: 0x{:X}", codepoint);
    
    if codepoint > 0xFFFF {
        let codepoint = codepoint - 0x10000;
        let high_surrogate = 0xD800 + ((codepoint >> 10) & 0x3FF);
        let low_surrogate = 0xDC00 + (codepoint & 0x3FF);
        println!("High surrogate: 0x{:X}", high_surrogate);
        println!("Low surrogate: 0x{:X}", low_surrogate);
        println!("Encoded: {:04X} {:04X}", high_surrogate, low_surrogate);
    }
    
    // Test decode
    let high = 0xD83D;
    let low = 0xDE00;
    let high_val = (high - 0xD800) as u32;
    let low_val = (low - 0xDC00) as u32;
    let decoded_cp = 0x10000 + ((high_val << 10) | low_val);
    println!("Decoded codepoint: 0x{:X}", decoded_cp);
    if let Some(c) = char::from_u32(decoded_cp) {
        println!("Decoded char: {}", c);
    }
}
