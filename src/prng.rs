use crate::gamma_constants::{GAMMA_N, GAMMA_SQRT2_RATIOS, GAMMA_E_RATIOS, GAMMA_PI_RATIOS};

const SCRATCHPAD_SIZE: usize = 64 * 1024;
const REKEY_INTERVAL: u64 = 64;

#[derive(Debug, Clone)]
pub struct GammaStream {
    state_sqrt2: [[u64; 4]; GAMMA_N],
    state_e: [[u64; 4]; GAMMA_N],
    state_pi: [[u64; 4]; GAMMA_N],
    tick_count: u64,
    chacha_key: [u32; 8],
    chacha_nonce: [u32; 2],
    chacha_counter: u64,
    chacha_blocks_used: u64,
    buffer: [u8; 64],
    buf_pos: usize,
    scratchpad: [u8; SCRATCHPAD_SIZE],
}

/* ---------- 256-bit fixed-point arithmetic ---------- */

#[inline]
fn mul256x256(a: &[u64; 4], b: &[u64; 4]) -> [u64; 8] {
    let mut r = [0u64; 8];
    for i in 0..4 {
        let mut carry = 0u64;
        for j in 0..4 {
            let p = (a[i] as u128) * (b[j] as u128);
            let lo = p as u64;
            let hi = (p >> 64) as u64;
            let s = (r[i + j] as u128) + (lo as u128);
            r[i + j] = s as u64;
            let c = (s >> 64) as u64;
            let s2 = (r[i + j + 1] as u128) + (hi as u128) + (c as u128) + (carry as u128);
            r[i + j + 1] = s2 as u64;
            carry = (s2 >> 64) as u64;
        }
        for k in (i + 5)..8 {
            let s = (r[k] as u128) + (carry as u128);
            r[k] = s as u64;
            carry = (s >> 64) as u64;
        }
    }
    r
}

#[inline]
fn q128_mul(a: &[u64; 4], b: &[u64; 4]) -> [u64; 4] {
    let p = mul256x256(a, b);
    [p[2], p[3], p[4], p[5]]
}

#[inline]
fn q128_add(a: &[u64; 4], b: &[u64; 4]) -> [u64; 4] {
    let mut out = [0u64; 4];
    let mut carry = 0u64;
    for i in 0..4 {
        let s = (a[i] as u128) + (b[i] as u128) + (carry as u128);
        out[i] = s as u64;
        carry = (s >> 64) as u64;
    }
    out
}

#[inline]
fn seed_expand(st: &mut u64) -> u64 {
    *st ^= *st >> 12;
    *st ^= *st << 25;
    *st ^= *st >> 27;
    *st = st.wrapping_mul(0x2545F4914F6CDD1D);
    *st
}

/* ---------- generic engine tick (Layer 1 core) ---------- */

fn tick_engine(st: &mut [[u64; 4]; GAMMA_N], ratios: &[[u64; 4]; GAMMA_N], tick: u64) {
    // Fractional derivative
    for i in 0..GAMMA_N {
        st[i] = q128_mul(&st[i], &ratios[i]);
    }
    // Intra-coeff Feistel mixing
    for i in 0..GAMMA_N {
        let mut a = st[i][0];
        let mut b = st[i][1];
        let mut c = st[i][2];
        let mut d = st[i][3];
        let t0 = (a ^ tick).wrapping_mul(0xFF51AFD7ED558CCD);
        let t0 = t0 ^ (t0 >> 33);
        b ^= t0;
        let t1 = (c ^ (!tick)).wrapping_mul(0xC4CEB9FE1A85EC53);
        let t1 = t1 ^ (t1 >> 33);
        d ^= t1;
        let mut cross = a ^ b;
        c = c.wrapping_add(cross);
        d ^= (cross >> 17) | (cross << 47);
        cross = c ^ d;
        a = a.wrapping_add(cross);
        b ^= (cross >> 31) | (cross << 33);
        st[i][0] = a; st[i][1] = b; st[i][2] = c; st[i][3] = d;
    }
    // Inter-coeff diffusion
    for i in 0..GAMMA_N - 1 {
        st[i][0] ^= st[i + 1][3];
        st[i + 1][1] ^= st[i][2];
    }
    st[GAMMA_N - 1][0] ^= st[0][3];
    st[0][1] ^= st[GAMMA_N - 1][2];
    // Constant-time feedback
    let p0 = ((tick.wrapping_mul(7)).wrapping_add(13) % (GAMMA_N as u64)) as usize;
    let p1 = ((tick.wrapping_mul(13)).wrapping_add(7) % (GAMMA_N as u64)) as usize;
    let p2 = ((tick.wrapping_mul(31)).wrapping_add(1) % (GAMMA_N as u64)) as usize;
    let p3 = ((tick.wrapping_mul(59)).wrapping_add(17) % (GAMMA_N as u64)) as usize;
    let mut out = 0u64;
    for i in 0..GAMMA_N {
        out ^= st[i][0].wrapping_add(st[i][1]);
    }
    out ^= tick;
    out ^= out >> 33;
    out = out.wrapping_mul(0xFF51AFD7ED558CCD);
    out ^= out >> 27;
    out = out.wrapping_mul(0x81DADEF4BC2DD44D);
    out ^= out >> 31;
    out ^= tick;
    st[0][0] = st[0][0].wrapping_add(out);
    st[0][2] ^= out;
    st[GAMMA_N - 1][1] ^= (out >> 17) | (out << 47);
    st[GAMMA_N - 1][3] = st[GAMMA_N - 1][3].wrapping_add((out << 11) | (out >> 53));
    st[p0][0] ^= out ^ 0x9E3779B97F4A7C15;
    st[p1][1] = st[p1][1].wrapping_add(out ^ 0xC4CEB9FE1A85EC53);
    st[p2][2] ^= out ^ 0xFF51AFD7ED558CCD;
    st[p3][3] = st[p3][3].wrapping_add(out ^ 0x81DADEF4BC2DD44D);
}

/* ---------- Layer 5: Neural nonlinear mixing ---------- */

fn global_hash(s1: &[[u64; 4]; GAMMA_N], s2: &[[u64; 4]; GAMMA_N], s3: &[[u64; 4]; GAMMA_N], tick: u64) -> u64 {
    let mut h = tick;
    for i in 0..GAMMA_N {
        h ^= s1[i][0].wrapping_add(s1[i][1]).wrapping_add(s1[i][2]).wrapping_add(s1[i][3]);
        h ^= s2[i][0].wrapping_add(s2[i][1]).wrapping_add(s2[i][2]).wrapping_add(s2[i][3]);
        h ^= s3[i][0].wrapping_add(s3[i][1]).wrapping_add(s3[i][2]).wrapping_add(s3[i][3]);
    }
    h ^= h >> 33;
    h = h.wrapping_mul(0xFF51AFD7ED558CCD);
    h ^= h >> 33;
    h
}

fn neural_mix(w: &mut [u64; 4], tick: u64, engine_id: usize, coeff_idx: usize, ghash: u64) {
    let mut seed = tick ^ ghash;
    seed ^= (engine_id as u64).wrapping_mul(0x9E3779B97F4A7C15);
    seed ^= (coeff_idx as u64).wrapping_mul(0xC4CEB9FE1A85EC53);
    seed ^= seed >> 33;
    seed = seed.wrapping_mul(0x2545F4914F6CDD1D);
    seed ^= seed >> 33;
    let a = w[0];
    let b = w[1];
    let c = w[2];
    let d = w[3];
    let w1 = (seed ^ 0xFF51AFD7ED558CCD).wrapping_mul(0x2545F4914F6CDD1D);
    let w2 = (seed ^ 0xC4CEB9FE1A85EC53).wrapping_mul(0x81DADEF4BC2DD44D);
    let w3 = (seed ^ 0x81DADEF4BC2DD44D).wrapping_mul(0xFF51AFD7ED558CCD);
    let w4 = (seed ^ 0x2545F4914F6CDD1D).wrapping_mul(0xC4CEB9FE1A85EC53);
    let mut h1 = (a ^ w1).wrapping_add(b & w2);
    let mut h2 = (b ^ w2).wrapping_mul(c | w3);
    let mut h3 = (c ^ w3).wrapping_add(d ^ w4);
    let mut h4 = (d ^ w4).wrapping_mul(a & w1);
    h1 ^= h1 >> 33; h1 = h1.wrapping_mul(0xFF51AFD7ED558CCD); h1 ^= h1 >> 33;
    h2 ^= h2 >> 27; h2 = h2.wrapping_mul(0xC4CEB9FE1A85EC53); h2 ^= h2 >> 27;
    h3 ^= h3 >> 31; h3 = h3.wrapping_mul(0x81DADEF4BC2DD44D); h3 ^= h3 >> 31;
    h4 ^= h4 >> 17; h4 = h4.wrapping_mul(0x2545F4914F6CDD1D); h4 ^= h4 >> 17;
    w[0] = a ^ h1 ^ ((h2 >> 17) | (h2 << 47));
    w[1] = b ^ h2 ^ ((h3 >> 31) | (h3 << 33));
    w[2] = c ^ h3 ^ ((h4 >> 47) | (h4 << 17));
    w[3] = d ^ h4 ^ ((h1 >> 11) | (h1 << 53));
}

/* ---------- Layer 3: Self-shrinking extraction ---------- */

fn self_shrinking_extract(
    s1: &[[u64; 4]; GAMMA_N],
    s2: &[[u64; 4]; GAMMA_N],
    s3: &[[u64; 4]; GAMMA_N],
    out: &mut [u8],
) -> usize {
    let mut dst_bit = 0usize;
    for e in 0..3 {
        let st = if e == 0 { s1 } else if e == 1 { s2 } else { s3 };
        for i in 0..GAMMA_N {
            for w_idx in 0..4 {
                if (dst_bit >> 3) >= out.len() { return (dst_bit + 7) >> 3; }
                let word = st[i][w_idx];
                for b in (0..64).step_by(2) {
                    if (dst_bit >> 3) >= out.len() { return (dst_bit + 7) >> 3; }
                    let b0 = (word >> b) & 1;
                    if b0 != 0 {
                        let b1 = (word >> (b + 1)) & 1;
                        out[dst_bit >> 3] |= (b1 as u8) << (dst_bit & 7);
                        dst_bit += 1;
                    }
                }
            }
        }
    }
    (dst_bit + 7) >> 3
}

/* ---------- Layer 2: Memory-hard scratchpad ---------- */

fn memory_hard(seed: &[u8; 64], pad: &mut [u8; SCRATCHPAD_SIZE]) {
    let mut prev = *seed;
    for (i, chunk) in pad.chunks_exact_mut(64).enumerate() {
        let ctr = i as u64;
        let mut w = [0u64; 8];
        for j in 0..8 {
            let off = j * 8;
            w[j] = u64::from_le_bytes(prev[off..off+8].try_into().unwrap());
        }
        w[0] ^= ctr.wrapping_mul(0xFF51AFD7ED558CCD);
        w[1] ^= ctr.wrapping_mul(0xC4CEB9FE1A85EC53);
        w[2] ^= ctr.wrapping_mul(0x2545F4914F6CDD1D);
        w[3] ^= ctr.wrapping_mul(0x81DADEF4BC2DD44D);
        w[4] ^= !w[0]; w[5] ^= !w[1]; w[6] ^= !w[2]; w[7] ^= !w[3];
        for k in 0..8 {
            w[k] ^= w[k] >> 33;
            w[k] = w[k].wrapping_mul(0xFF51AFD7ED558CCD);
            w[k] ^= w[k] >> 33;
        }
        let mut block = [0u8; 64];
        for j in 0..8 {
            let off = j * 8;
            block[off..off+8].copy_from_slice(&w[j].to_le_bytes());
        }
        chunk.copy_from_slice(&block);
        prev = block;
    }
    for i in 64..SCRATCHPAD_SIZE {
        pad[i] ^= pad[i - 64] ^ (((i >> 6) + 1) as u8);
    }
    for i in (0..SCRATCHPAD_SIZE - 1).rev() {
        pad[i] ^= pad[i + 1] ^ (((i >> 6) + 1) as u8);
    }
    for i in 1..SCRATCHPAD_SIZE {
        pad[i] ^= pad[i - 1].wrapping_add((i & 0xFF) as u8);
    }
}

fn xor_compress(pad: &[u8; SCRATCHPAD_SIZE], out: &mut [u8; 40]) {
    let mut block = [0u8; 64];
    for (i, &b) in pad.iter().enumerate() {
        block[i & 63] ^= b;
    }
    for r in 0..4 {
        for i in 0..64 {
            block[i] ^= block[(i + 1) & 63].wrapping_add(r as u8);
        }
    }
    out.copy_from_slice(&block[..40]);
}

/* ---------- Layer 4: Temporal poison ---------- */

#[cfg(target_arch = "x86_64")]
#[inline]
fn read_tsc() -> u64 {
    unsafe { core::arch::x86_64::_rdtsc(); }
    0
}

#[cfg(not(target_arch = "x86_64"))]
#[inline]
fn read_tsc() -> u64 {
    0
}

/* ---------- ChaCha20 block ---------- */

const CHACHA_CONST: [u32; 4] = [0x61707865, 0x3320646e, 0x79622d32, 0x6b206574];

fn qr_arr(w: &mut [u32; 16], a: usize, b: usize, c: usize, d: usize) {
    w[a] = w[a].wrapping_add(w[b]); w[d] ^= w[a]; w[d] = w[d].rotate_left(16);
    w[c] = w[c].wrapping_add(w[d]); w[b] ^= w[c]; w[b] = w[b].rotate_left(12);
    w[a] = w[a].wrapping_add(w[b]); w[d] ^= w[a]; w[d] = w[d].rotate_left(8);
    w[c] = w[c].wrapping_add(w[d]); w[b] ^= w[c]; w[b] = w[b].rotate_left(7);
}

fn chacha20_block(key: &[u32; 8], nonce: &[u32; 2], counter: u64, out: &mut [u8; 64]) {
    let mut state = [0u32; 16];
    state[0] = CHACHA_CONST[0]; state[1] = CHACHA_CONST[1];
    state[2] = CHACHA_CONST[2]; state[3] = CHACHA_CONST[3];
    for i in 0..8 { state[4 + i] = key[i]; }
    state[12] = counter as u32;
    state[13] = (counter >> 32) as u32;
    state[14] = nonce[0];
    state[15] = nonce[1];
    let mut w = state;
    for _ in 0..10 {
        qr_arr(&mut w, 0, 4, 8, 12);
        qr_arr(&mut w, 1, 5, 9, 13);
        qr_arr(&mut w, 2, 6, 10, 14);
        qr_arr(&mut w, 3, 7, 11, 15);
        qr_arr(&mut w, 0, 5, 10, 15);
        qr_arr(&mut w, 1, 6, 11, 12);
        qr_arr(&mut w, 2, 7, 8, 13);
        qr_arr(&mut w, 3, 4, 9, 14);
    }
    for i in 0..16 {
        w[i] = w[i].wrapping_add(state[i]);
    }
    for i in 0..16 {
        out[i*4+0] = w[i] as u8;
        out[i*4+1] = (w[i] >> 8) as u8;
        out[i*4+2] = (w[i] >> 16) as u8;
        out[i*4+3] = (w[i] >> 24) as u8;
    }
}

fn load_key_nonce(mat: &[u8; 40], key: &mut [u32; 8], nonce: &mut [u32; 2]) {
    for i in 0..8 {
        key[i] = (mat[i*4] as u32)
            | ((mat[i*4+1] as u32) << 8)
            | ((mat[i*4+2] as u32) << 16)
            | ((mat[i*4+3] as u32) << 24);
    }
    nonce[0] = (mat[32] as u32)
        | ((mat[33] as u32) << 8)
        | ((mat[34] as u32) << 16)
        | ((mat[35] as u32) << 24);
    nonce[1] = (mat[36] as u32)
        | ((mat[37] as u32) << 8)
        | ((mat[38] as u32) << 16)
        | ((mat[39] as u32) << 24);
}

/* ---------- v4 rekey orchestrator ---------- */

impl GammaStream {
    pub fn new(seed: u64) -> Self {
        let mut st = seed;
        let mut state_sqrt2 = [[0u64; 4]; GAMMA_N];
        let mut state_e = [[0u64; 4]; GAMMA_N];
        let mut state_pi = [[0u64; 4]; GAMMA_N];
        for i in 0..GAMMA_N {
            for j in 0..4 {
                state_sqrt2[i][j] = seed_expand(&mut st);
                state_e[i][j] = seed_expand(&mut st);
                state_pi[i][j] = seed_expand(&mut st);
            }
        }
        let mut gs = GammaStream {
            state_sqrt2, state_e, state_pi,
            tick_count: 0,
            chacha_key: [0; 8],
            chacha_nonce: [0; 2],
            chacha_counter: 0,
            chacha_blocks_used: 0,
            buffer: [0; 64],
            buf_pos: 64,
            scratchpad: [0; SCRATCHPAD_SIZE],
        };
        for t in 1..=32 {
            tick_engine(&mut gs.state_sqrt2, &GAMMA_SQRT2_RATIOS, t);
            tick_engine(&mut gs.state_e, &GAMMA_E_RATIOS, t);
            tick_engine(&mut gs.state_pi, &GAMMA_PI_RATIOS, t);
        }
        gs.tick_count = 32;
        gs.rekey_chacha();
        gs.chacha_next_block();
        gs
    }

    pub fn reseed(&mut self, seed: u64) {
        let mut st = seed;
        for i in 0..GAMMA_N {
            for j in 0..4 {
                self.state_sqrt2[i][j] ^= seed_expand(&mut st);
                self.state_e[i][j] ^= seed_expand(&mut st);
                self.state_pi[i][j] ^= seed_expand(&mut st);
            }
        }
        for i in 0..8 {
            let t = self.tick_count + i + 1;
            tick_engine(&mut self.state_sqrt2, &GAMMA_SQRT2_RATIOS, t);
            tick_engine(&mut self.state_e, &GAMMA_E_RATIOS, t);
            tick_engine(&mut self.state_pi, &GAMMA_PI_RATIOS, t);
        }
        self.tick_count += 8;
        self.rekey_chacha();
        self.chacha_next_block();
    }

    fn rekey_chacha(&mut self) {
        self.tick_count += 1;
        tick_engine(&mut self.state_sqrt2, &GAMMA_SQRT2_RATIOS, self.tick_count);
        tick_engine(&mut self.state_e, &GAMMA_E_RATIOS, self.tick_count);
        tick_engine(&mut self.state_pi, &GAMMA_PI_RATIOS, self.tick_count);
        let ghash = global_hash(&self.state_sqrt2, &self.state_e, &self.state_pi, self.tick_count);
        for i in 0..GAMMA_N {
            neural_mix(&mut self.state_sqrt2[i], self.tick_count, 0, i, ghash);
            neural_mix(&mut self.state_e[i], self.tick_count, 1, i, ghash);
            neural_mix(&mut self.state_pi[i], self.tick_count, 2, i, ghash);
        }
        let mut seed_material = [0u8; 64];
        let got = self_shrinking_extract(&self.state_sqrt2, &self.state_e, &self.state_pi, &mut seed_material);
        if got < 40 {
            let mut h = 0u64;
            for i in 0..got {
                h = h.wrapping_mul(0xFF51AFD7ED558CCD) ^ (seed_material[i] as u64);
            }
            for i in got..64 {
                h = h.wrapping_mul(0xC4CEB9FE1A85EC53);
                h ^= h >> 33;
                seed_material[i] = h as u8;
            }
        }
        memory_hard(&seed_material, &mut self.scratchpad);
        let mut key_nonce = [0u8; 40];
        xor_compress(&self.scratchpad, &mut key_nonce);
        let tsc = 0u64;
        for i in 0..8 {
            key_nonce[32 + i] ^= (tsc >> (i * 8)) as u8;
        }
        load_key_nonce(&key_nonce, &mut self.chacha_key, &mut self.chacha_nonce);
        self.chacha_counter = 0;
        self.chacha_blocks_used = 0;
    }

    fn chacha_next_block(&mut self) {
        if self.chacha_blocks_used >= REKEY_INTERVAL {
            self.rekey_chacha();
        }
        chacha20_block(&self.chacha_key, &self.chacha_nonce, self.chacha_counter, &mut self.buffer);
        self.chacha_counter += 1;
        self.chacha_blocks_used += 1;
        self.buf_pos = 0;
    }

    pub fn next_u64(&mut self) -> u64 {
        if self.buf_pos + 8 > 64 {
            self.chacha_next_block();
        }
        let mut v = 0u64;
        for i in 0..8 {
            v |= (self.buffer[self.buf_pos + i] as u64) << (i * 8);
        }
        self.buf_pos += 8;
        v
    }

    pub fn fill_bytes(&mut self, buf: &mut [u8]) {
        let mut i = 0usize;
        while i < buf.len() {
            if self.buf_pos >= 64 {
                self.chacha_next_block();
            }
            let avail = 64 - self.buf_pos;
            let need = buf.len() - i;
            let take = if avail < need { avail } else { need };
            buf[i..i+take].copy_from_slice(&self.buffer[self.buf_pos..self.buf_pos+take]);
            self.buf_pos += take;
            i += take;
        }
    }
}
