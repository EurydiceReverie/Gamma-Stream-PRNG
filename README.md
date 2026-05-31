# Gamma-Stream PRNG (Rust)

A cryptographically-seeded PRNG using fractional calculus with Gamma functions, hardened with 5 security layers and ChaCha20 output.

Zero external dependencies — std only.

## Build

```bash
cargo build --release
```

## Test

```bash
cargo run --release --bin test
```

## Usage

```bash
# Auto-generated seed (different every run)
cargo run --release

# Fixed seed (reproducible)
cargo run --release -- 0xDEADBEEFCAFEBABE
```

Output: 16 deterministic values after warmup, reseed demo, then 1 MiB written to `random_rs_v4.bin`.

## Sample Output

```
Gamma-Stream PRNG v4 (Rust implementation)
Engines: sqrt2 + e + pi | ChaCha20 | 5 security layers
Seed: 0xDEADBEEFCAFEBABE
First 16 outputs (after 32-tick warmup + all layers):
  0: 0x82EE681D338B86D9
  1: 0x0A38CACB4BF66ED7
  2: 0x638E016AAB04438C
  3: 0x6F13D28AA2FB7F71
  4: 0x509EB8F26C3135F0
  5: 0x442026DF9D7B1CA0
  6: 0xB7DC1108F6441C60
  7: 0xA2ED09E9D1594C7C
  8: 0x04FA1137F4C7D820
  9: 0x8E2D67F63FBE51A2
 10: 0x4AA6B8D46106EE2C
 11: 0x8CA71ED9C7EDCED9
 12: 0x1AC9823D30FEAEC5
 13: 0xBCD3BAE2A9095904
 14: 0xAD35B554E5B6B16B
 15: 0x6D4BD21CF53CECD3

Reseeding with 0xCAFEBABE...
Next 8 outputs after reseed:
  0: 0x593A5A5CF3CD97D2
  1: 0x9D3D708B93290C65
  2: 0x1EA4DA4342F76632
  3: 0xD70E366AC9B460F3
  4: 0x04B1697B67479C6A
  5: 0x343ACE6A7D28F72E
  6: 0xA52C6384DD659922
  7: 0xEBD0F8A92021608C
```

## Library Usage

```rust
use gamma_stream::prng::GammaStream;

let mut gs = GammaStream::new(0xDEADBEEFCAFEBABE);

let value = gs.next_u64();           // single value
let mut buf = [0u8; 1024];
gs.fill_bytes(&mut buf);             // bulk fill

gs.reseed(0xCAFEBABE);               // optional reseed
```

## API

| Method | Description |
|--------|-------------|
| `GammaStream::new(seed)` | Initialize with 64-bit seed |
| `gs.next_u64()` | Get next 64-bit random value |
| `gs.fill_bytes(buf)` | Fill slice with random bytes |
| `gs.reseed(new_seed)` | Reseed with new entropy |

## Security Layers

1. **Multi-Alpha** — 3 parallel engines (√2, e, π) × 65 Q128.128 coefficients
2. **Neural MLP** — nonlinear mixing per coefficient with engine-specific seeds
3. **Self-Shrinking** — NP-hard extraction from generator output
4. **Memory-Hard** — 64 KB scratchpad with 3-pass diffusion
5. **Temporal Poison** — RDTSC-based forward secrecy (production mode)

Final output via ChaCha20 rekeyed every 4 KB.

## Regenerating Constants

```bash
python gen_v4_constants.py
```

Generates `src/gamma_constants.rs` from high-precision Gamma ratios.
