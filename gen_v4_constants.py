import mpmath
mpmath.mp.dps = 120

alphas = {
    "sqrt2": mpmath.sqrt(2),
    "e": mpmath.e,
    "pi": mpmath.pi,
}

for name, alpha in alphas.items():
    fixed = []
    for i in range(65):
        k = i + 1
        ratio = mpmath.gamma(k+1) / mpmath.gamma(k - alpha + 1)
        val = int(mpmath.nint(ratio * (2**128)))
        w = []
        for _ in range(4):
            w.append(val & 0xFFFFFFFFFFFFFFFF)
            val >>= 64
        fixed.append(w)

    with open(f"gamma_constants_c_v4_{name}.h", "w") as f:
        f.write(f"/* Auto-generated Gamma-Stream v4 constants ({name}) -- DO NOT EDIT */\n")
        f.write(f"#ifndef GAMMA_CONSTANTS_{name.upper()}_H\n")
        f.write(f"#define GAMMA_CONSTANTS_{name.upper()}_H\n")
        f.write("#include <stdint.h>\n")
        f.write(f"#define GAMMA_{name.upper()}_RATIOS " + "{ ")
        for i, w in enumerate(fixed):
            if i > 0: f.write(", ")
            f.write(f"{{0x{w[0]:016x}ULL, 0x{w[1]:016x}ULL, 0x{w[2]:016x}ULL, 0x{w[3]:016x}ULL}}")
        f.write(" }\n")
        f.write("#endif\n")

    with open(f"gamma_constants_rs_v4_{name}.rs", "w") as f:
        f.write(f"// Auto-generated Gamma-Stream v4 constants ({name}) -- DO NOT EDIT\n")
        f.write(f"pub const GAMMA_{name.upper()}_RATIOS: [[u64; 4]; 65] = [\n")
        for i, w in enumerate(fixed):
            f.write(f"    [0x{w[0]:016x}, 0x{w[1]:016x}, 0x{w[2]:016x}, 0x{w[3]:016x}], // k={i+1}\n")
        f.write("];\n")

print("Generated v4 constants for sqrt2, e, pi")
