use gamma_stream::prng::GammaStream;
use std::time::{SystemTime, UNIX_EPOCH, Instant};

fn generate_seed() -> u64 {
    let mut seed: u64 = 0;
    // Time entropy
    seed ^= SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos() as u64;
    seed = seed.wrapping_mul(0x9E3779B97F4A7C15);
    // Instant entropy (high-res timer)
    let t = Instant::now();
    seed ^= (t.elapsed().as_nanos() as u64).wrapping_mul(0xC4CEB9FE1A85EC53);
    // PID entropy
    seed ^= (std::process::id() as u64).wrapping_mul(0xFF51AFD7ED558CCD);
    // Address entropy
    let addr = &seed as *const u64 as u64;
    seed ^= addr.wrapping_mul(0x2545F4914F6CDD1D);
    // Final mix
    seed ^= seed >> 33;
    seed = seed.wrapping_mul(0xFF51AFD7ED558CCD);
    seed ^= seed >> 33;
    seed = seed.wrapping_mul(0xC4CEB9FE1A85EC53);
    seed ^= seed >> 33;
    seed
}

fn main() {
    let mut auto_seed = false;
    let seed = std::env::args()
        .nth(1)
        .and_then(|s| {
            let ss = s.trim_start_matches("0x").trim_start_matches("0X");
            u64::from_str_radix(ss, 16).ok()
        })
        .unwrap_or_else(|| {
            auto_seed = true;
            generate_seed()
        });

    let mut gs = GammaStream::new(seed);

    println!("Gamma-Stream PRNG v4 (Rust implementation)");
    println!("Engines: sqrt2 + e + pi | ChaCha20 | 5 security layers");
    if auto_seed {
        println!("Seed: 0x{:016X} (auto-generated)", seed);
    } else {
        println!("Seed: 0x{:016X}", seed);
    }
    println!("First 16 outputs (after 32-tick warmup + all layers):");
    for i in 0..16 {
        let v = gs.next_u64();
        println!("{:3}: 0x{:016X}", i, v);
    }

    println!("\nReseeding with 0xCAFEBABE...");
    gs.reseed(0xCAFEBABE);
    println!("Next 8 outputs after reseed:");
    for i in 0..8 {
        let v = gs.next_u64();
        println!("{:3}: 0x{:016X}", i, v);
    }

    let mut buf = vec![0u8; 1024 * 1024];
    gs.fill_bytes(&mut buf);
    std::fs::write("random_rs_v4.bin", &buf).expect("write failed");
    println!("\nWrote {} bytes to random_rs_v4.bin", buf.len());
}
