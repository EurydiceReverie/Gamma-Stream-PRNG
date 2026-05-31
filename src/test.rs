use gamma_stream::prng::GammaStream;

fn main() {
    println!("=== Gamma-Stream v4 Rust Test Suite ===\n");

    // Test 1: Deterministic output
    let mut gs = GammaStream::new(0xDEADBEEFCAFEBABE);
    let first = gs.next_u64();
    print!("Test 1 - Deterministic init: ");
    if first == 0x82EE681D338B86D9 {
        println!("PASS (0x{:016X})", first);
    } else {
        println!("FAIL (got 0x{:016X}, expected 0x82EE681D338B86D9)", first);
        std::process::exit(1);
    }

    // Test 2: Different seed produces different output
    let mut gs2 = GammaStream::new(0x1234567890ABCDEF);
    let first2 = gs2.next_u64();
    print!("Test 2 - Different seed:       ");
    if first2 != first {
        println!("PASS (0x{:016X} != 0x{:016X})", first2, first);
    } else {
        println!("FAIL (same output for different seed)");
        std::process::exit(1);
    }

    // Test 3: Same seed produces same output
    let mut gs3 = GammaStream::new(0xDEADBEEFCAFEBABE);
    let first3 = gs3.next_u64();
    print!("Test 3 - Same seed same output: ");
    if first3 == first {
        println!("PASS");
    } else {
        println!("FAIL");
        std::process::exit(1);
    }

    // Test 4: Bulk fill produces correct size
    let mut buf = [0u8; 1024];
    let mut gs4 = GammaStream::new(0xDEADBEEFCAFEBABE);
    gs4.fill_bytes(&mut buf);
    let nonzero = buf.iter().filter(|&&b| b != 0).count();
    print!("Test 4 - Bulk fill (1024B):     ");
    if nonzero > 900 {
        println!("PASS ({}/1024 non-zero bytes)", nonzero);
    } else {
        println!("FAIL (only {}/1024 non-zero)", nonzero);
        std::process::exit(1);
    }

    // Test 5: Reseed changes output
    let mut gs5 = GammaStream::new(0xDEADBEEFCAFEBABE);
    let mut before = [0u64; 4];
    for i in 0..4 { before[i] = gs5.next_u64(); }
    gs5.reseed(0xCAFEBABE);
    let mut after = [0u64; 4];
    for i in 0..4 { after[i] = gs5.next_u64(); }
    let changed = before.iter().zip(after.iter()).filter(|(a, b)| a != b).count();
    print!("Test 5 - Reseed changes output: ");
    if changed > 0 {
        println!("PASS ({}/4 values changed)", changed);
    } else {
        println!("FAIL");
        std::process::exit(1);
    }

    println!("\nAll tests passed.");
}
