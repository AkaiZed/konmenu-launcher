"""Rebuilds the patched MascotTable.exe from MascotTable.exe.bak.

Usage: python scripts/patch_mascot_table.py [K-ON! data folder]
Default folder: data/ in this project. Only MascotTable.exe is patched, not the other 14 programs.
"""
import ctypes, struct, os, shutil, sys

data_dir = os.path.abspath(sys.argv[1]) if len(sys.argv) > 1 else os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "data")
app_dir = os.path.join(data_dir, "app")
if not os.path.isfile(os.path.join(app_dir, "MascotTable.exe")):
    sys.exit(f"MascotTable.exe not found in {app_dir}")
bak_path = os.path.join(app_dir, "MascotTable.exe.bak")
exe_path = os.path.join(app_dir, "MascotTable.exe")
if not os.path.exists(bak_path):
    shutil.copy2(exe_path, bak_path)

raw_exe = open(bak_path, "rb").read()
idx_pos = raw_exe.find(b"IDX2", 0x10000)
magic, ver, count, total_sz, data_start = struct.unpack_from("<4sHHII", raw_exe, idx_pos)
orig_idx = bytearray(raw_exe[idx_pos : idx_pos + total_sz])

entries = []
for i in range(count):
    e_off, e_sz, e_fl, e_res, name_b = struct.unpack_from("<IIII32s", orig_idx, 0x420 + i * 48)
    name = name_b.split(b"\x00", 1)[0].decode("cp932", "replace")
    blob = bytearray(orig_idx[e_off : e_off + e_sz])
    entries.append([name, e_fl, e_res, name_b, blob])

orig_sd = entries[4][4]
assert entries[4][0] == "main.sd" and len(orig_sd) == 0x1290

def u16(v): return struct.pack("<H", v)
def u32(v): return struct.pack("<I", v)
def imm(v): return b"\x00" + u32(v)
def loc(v): return b"\x02" + u32(v)
def expr_mul(var_id, factor): return b"\x06" + loc(var_id) + imm(factor) + b"\x05\x2a\x06"
def expr_eq(var_id, val): return b"\x06" + loc(var_id) + imm(val) + b"\x05\x3d\x06"
def expr_gt(var_id, val): return b"\x06" + loc(var_id) + imm(val) + b"\x05\x3e\x06"
def expr_ge(var_id, val): return b"\x06" + loc(var_id) + imm(val) + b"\x05\x5d\x06"
def sub_imm(var_id, val): return u16(0x0009) + loc(var_id) + b"\x06" + loc(var_id) + imm(val) + b"\x05\x2d\x06"
def add_imm(var_id, val): return u16(0x0009) + loc(var_id) + b"\x06" + loc(var_id) + imm(val) + b"\x05\x2b\x06"
def expr_ge_var(var_a, var_b): return b"\x06" + loc(var_a) + loc(var_b) + b"\x05\x5d\x06"
def set_imm(var_id, val): return u16(0x0009) + loc(var_id) + imm(val)
def set_vis(sprite_id, visible): return u16(0x0073) + imm(sprite_id) + imm(visible)
def set_vis_loc(var_id, visible): return u16(0x0073) + loc(var_id) + imm(visible)
def set_uv_imm(sprite_id, ux, uy): return u16(0x0078) + imm(sprite_id) + imm(ux) + imm(uy)
def set_uv_var(sprite_id, var_x, factor_x, imm_y=0):
    return u16(0x0078) + imm(sprite_id) + expr_mul(var_x, factor_x) + imm(imm_y)
def jmp(addr): return u16(0x0018) + b"\x03" + u32(addr)
def gosub(addr): return u16(0x0016) + b"\x03" + u32(addr)
def if_not_jmp(expr_bytes, else_addr): return u16(0x000f) + expr_bytes + u16(0x0007) + u32(else_addr)

# 1. Center sprite 8 (yui02.el, 96x96) on Yui's chair at (98, 46)
assert orig_sd[0x029d:0x02ae] == b"\x6f\x00\x00\x08\x00\x00\x00\x00\x70\x00\x00\x00\x00\x10\x00\x00\x00"
struct.pack_into("<I", orig_sd, 0x02a5, 98)
struct.pack_into("<I", orig_sd, 0x02aa, 46)

# 1b. Set Azusa's initial sweat-drop wait timer local[11] at startup (0x03e0: 09 00 02 0b 00000000 00 00000000)
# to 10 ticks (2.0s) instead of 0 so Tick 1 never turns on sprite 7 before C++ 0x408f48 hides already-running MascotAzusa!
init_l11 = orig_sd.index(b"\x09\x00\x02\x0b\x00\x00\x00\x00\x00\x00\x00\x00")
struct.pack_into("<I", orig_sd, init_l11 + 8, 10)

# 2. Bump local_count from 0x15 (21) to 0x19 (25):
#    local[0x15] = Yui mode (0 = cake wobble yui00.el, 1 = singing/clapping yui02.el)
#    local[0x16] = Yui cake cycle counter
#    local[0x17] = member_anim_disabled (0 = ON [default], 1 = OFF)
#    local[0x18] = Yui target cycles before next singing dance (9 + RAND(7) = 9..15 cycles -> ~17-29 seconds!)
struct.pack_into("<H", orig_sd, 0x0e, 0x19)

base = len(orig_sd) # 0x1290
buf = bytearray()
def cur(): return base + len(buf)

# --- Subroutine 1: IPC Event handler (replaces gosub 0x086e) ---
# Handles PostMessageW(table_hwnd, 0x8010, 3, lParam):
#   lParam == 100 -> disable member animations (local[0x17] = 1)
#   lParam == 101 -> enable member animations  (local[0x17] = 0)
#   lParam == 1..5 -> normal seat hide (plus instant yui02.el hide for id==1 and ase00.el hide for id==5)
event_sub_addr = cur()
p_not_9 = len(buf)
buf += if_not_jmp(expr_eq(0, 9), 0)

# local[0] == 9: read IPC payload once via opcode 0x00a6(2, local[16], local[17], local[18])
buf += u16(0x00a6) + imm(2) + loc(0x10) + loc(0x11) + loc(0x12)

# Fast atomic full-table sync packet: lParam == 256 + active_5bit_mask + (32 if anim_disabled else 0)
# Synchronizes ALL 5 seats + yui02.el + ase00.el + member_anim toggle in ONE single 0x8010 tick!
p_not_atomic = len(buf)
buf += if_not_jmp(expr_ge(0x10, 256), 0)
buf += sub_imm(0x10, 256)

# Bit 5 (32): member_anim_disabled
p_b5_else = len(buf)
buf += if_not_jmp(expr_ge(0x10, 32), 0)
buf += sub_imm(0x10, 32)
buf += set_imm(0x17, 1)
j_b5_end = len(buf)
buf += jmp(0)
struct.pack_into("<I", buf, p_b5_else + len(if_not_jmp(expr_ge(0x10, 32), 0)) - 4, cur())
buf += set_imm(0x17, 0)
struct.pack_into("<I", buf, j_b5_end + 3, cur())

# Bit 4 (16): Azusa (sprite 5 + sweat drop sprite 7)
p_b4_else = len(buf)
buf += if_not_jmp(expr_ge(0x10, 16), 0)
buf += sub_imm(0x10, 16)
buf += set_vis(5, 0)
buf += set_vis(7, 0)
buf += set_imm(0x0a, 0)
j_b4_end = len(buf)
buf += jmp(0)
struct.pack_into("<I", buf, p_b4_else + len(if_not_jmp(expr_ge(0x10, 16), 0)) - 4, cur())
buf += set_vis(5, 1)
struct.pack_into("<I", buf, j_b4_end + 3, cur())

# Bit 3 (8), Bit 2 (4), Bit 1 (2): Tsumugi (4), Ritsu (3), Mio (2)
for bit_val, sp_id in [(8, 4), (4, 3), (2, 2)]:
    p_be = len(buf)
    buf += if_not_jmp(expr_ge(0x10, bit_val), 0)
    buf += sub_imm(0x10, bit_val)
    buf += set_vis(sp_id, 0)
    j_be = len(buf)
    buf += jmp(0)
    struct.pack_into("<I", buf, p_be + len(if_not_jmp(expr_ge(0x10, bit_val), 0)) - 4, cur())
    buf += set_vis(sp_id, 1)
    struct.pack_into("<I", buf, j_be + 3, cur())

# Bit 0 (1): Yui (sprite 1 + singing sprite 8)
p_b0_else = len(buf)
buf += if_not_jmp(expr_ge(0x10, 1), 0)
buf += set_vis(1, 0)
buf += set_uv_imm(1, 0, 0)
buf += set_vis(8, 0)
buf += set_imm(0x15, 0)
buf += set_imm(2, 0)
j_b0_end = len(buf)
buf += jmp(0)
struct.pack_into("<I", buf, p_b0_else + len(if_not_jmp(expr_ge(0x10, 1), 0)) - 4, cur())
buf += set_vis(1, 1)
struct.pack_into("<I", buf, j_b0_end + 3, cur())

buf += u16(0x0017)
struct.pack_into("<I", buf, p_not_atomic + len(if_not_jmp(expr_ge(0x10, 256), 0)) - 4, cur())

# Check lParam == 100 (OFF)
p_not_100 = len(buf)
buf += if_not_jmp(expr_eq(0x10, 100), 0)
buf += set_imm(0x17, 1)
buf += u16(0x0017)
struct.pack_into("<I", buf, p_not_100 + len(if_not_jmp(expr_eq(0x10, 100), 0)) - 4, cur())

# Check lParam == 101 (ON)
p_not_101 = len(buf)
buf += if_not_jmp(expr_eq(0x10, 101), 0)
buf += set_imm(0x17, 0)
buf += u16(0x0017)
struct.pack_into("<I", buf, p_not_101 + len(if_not_jmp(expr_eq(0x10, 101), 0)) - 4, cur())

# Normal seat hide: if local[16] > 0 (and <= 5)
p_not_gt0 = len(buf)
buf += if_not_jmp(expr_gt(0x10, 0), 0)
buf += set_vis_loc(0x10, 0)

p_not_azusa = len(buf)
buf += if_not_jmp(expr_eq(0x10, 5), 0)
buf += set_vis(7, 0)
struct.pack_into("<I", buf, p_not_azusa + len(if_not_jmp(expr_eq(0x10, 5), 0)) - 4, cur())

p_not_yui = len(buf)
buf += if_not_jmp(expr_eq(0x10, 1), 0)
buf += set_vis(8, 0)
buf += set_imm(0x15, 0)
buf += set_imm(2, 0)
struct.pack_into("<I", buf, p_not_yui + len(if_not_jmp(expr_eq(0x10, 1), 0)) - 4, cur())

struct.pack_into("<I", buf, p_not_gt0 + len(if_not_jmp(expr_gt(0x10, 0), 0)) - 4, cur())
buf += u16(0x0017)

# local[0] != 9 (i.e. 5 or 6 -> member returning to table): delegate to original 0x086e
struct.pack_into("<I", buf, p_not_9 + len(if_not_jmp(expr_eq(0, 9), 0)) - 4, cur())
buf += gosub(0x086e)
buf += u16(0x0017)

# --- Subroutine 2: Yui per-tick animation routine (replaces 0x09b2) ---
yui_sub_addr = cur()
buf += u16(0x007d) + loc(0x0f) + imm(1)
j_at_table = len(buf)
buf += if_not_jmp(expr_eq(0x0f, 0), 0)
buf += set_vis(8, 0)
buf += set_imm(0x15, 0)
buf += set_imm(2, 0)
buf += u16(0x0017)

struct.pack_into("<I", buf, j_at_table + len(if_not_jmp(expr_eq(0x0f, 0), 0)) - 4, cur())

j_after_wait = len(buf)
buf += if_not_jmp(expr_gt(3, 0), 0)
buf += u16(0x0009) + loc(3) + b"\x06" + loc(3) + imm(1) + b"\x05\x2d\x06"
buf += u16(0x0017)

struct.pack_into("<I", buf, j_after_wait + len(if_not_jmp(expr_gt(3, 0), 0)) - 4, cur())

j_sing = len(buf)
buf += if_not_jmp(expr_eq(0x15, 0), 0)

# Branch A: Normal cake wobble (yui00.el, sprite 1)
buf += set_vis(8, 0)
buf += u16(0x0009) + loc(2) + b"\x06" + loc(2) + imm(1) + b"\x05\x2b\x06"

cake_end_jumps = []
for step_idx, (fx, fy) in enumerate([(0, 1), (1, 1), (2, 1), (1, 1)], start=1):
    p_if = len(buf)
    buf += if_not_jmp(expr_eq(2, step_idx), 0)
    buf += set_imm(0x13, fx)
    buf += set_imm(0x14, fy)
    cake_end_jumps.append(len(buf))
    buf += jmp(0)
    struct.pack_into("<I", buf, p_if + len(if_not_jmp(expr_eq(2, step_idx), 0)) - 4, cur())

buf += set_imm(0x13, 0)
buf += set_imm(0x14, 0)
buf += set_imm(2, 0)

# Initialize target threshold local[0x18] on first cycle if 0 -> 9 + RAND(7) (~17-29s)
p_has_target = len(buf)
buf += if_not_jmp(expr_eq(0x18, 0), 0)
buf += u16(0x006c) + loc(0x18) + imm(7)
buf += add_imm(0x18, 9)
struct.pack_into("<I", buf, p_has_target + len(if_not_jmp(expr_eq(0x18, 0), 0)) - 4, cur())

# Increment cycle counter local[0x16]; trigger yui02.el singing only when local[0x16] >= local[0x18] (~17-29s)
buf += add_imm(0x16, 1)
p_trigger_sing = len(buf)
buf += if_not_jmp(expr_ge_var(0x16, 0x18), 0)
# reached threshold -> reset counter, roll next 9 + RAND(7) (~17-29s), switch to yui02.el singing!
buf += set_imm(0x16, 0)
buf += u16(0x006c) + loc(0x18) + imm(7)
buf += add_imm(0x18, 9)
buf += set_imm(0x15, 1)
buf += set_imm(3, 2)
buf += u16(0x0072) + imm(8) + imm(5) + imm(0) + imm(0)
j_done_toggle = len(buf)
buf += jmp(0)

struct.pack_into("<I", buf, p_trigger_sing + len(if_not_jmp(expr_ge_var(0x16, 0x18), 0)) - 4, cur())
buf += u16(0x006c) + loc(3) + imm(10)

struct.pack_into("<I", buf, j_done_toggle + 3, cur())

cake_apply = cur()
for jp in cake_end_jumps:
    struct.pack_into("<I", buf, jp + 3, cake_apply)

buf += u16(0x0078) + imm(1) + expr_mul(0x13, 0x40) + expr_mul(0x14, 0x80)
buf += u16(0x0017)

# Branch B: Restored yui02.el singing & clapping (12 ticks = 2.4s)
struct.pack_into("<I", buf, j_sing + len(if_not_jmp(expr_eq(0x15, 0), 0)) - 4, cur())
buf += set_uv_imm(1, 192, 0)
buf += set_vis(8, 1)

sing_end_jumps = []
for step_idx in range(12):
    p_if = len(buf)
    buf += if_not_jmp(expr_eq(2, step_idx), 0)
    buf += set_imm(0x13, step_idx % 6)
    buf += set_imm(2, step_idx + 1)
    sing_end_jumps.append(len(buf))
    buf += jmp(0)
    struct.pack_into("<I", buf, p_if + len(if_not_jmp(expr_eq(2, step_idx), 0)) - 4, cur())

buf += set_vis(8, 0)
buf += set_uv_imm(1, 0, 0)
buf += set_imm(2, 0)
buf += set_imm(0x15, 0)
buf += u16(0x006c) + loc(3) + imm(10)
buf += u16(0x0017)

sing_apply = cur()
for jp in sing_end_jumps:
    struct.pack_into("<I", buf, jp + 3, sing_apply)

buf += set_uv_var(8, 0x13, 0x60, 0)
buf += u16(0x0017)

# --- Subroutine 2b: Azusa wrapper around 0x10d5 (guarantees sprite 7 sweat drop is hidden whenever sprite 5 is hidden!) ---
azusa_sub_addr = cur()
buf += u16(0x007d) + loc(0x0f) + imm(5)
j_azusa_at_table = len(buf)
buf += if_not_jmp(expr_eq(0x0f, 0), 0)
buf += set_vis(7, 0)
buf += set_imm(0x0a, 0)
buf += u16(0x0017)
struct.pack_into("<I", buf, j_azusa_at_table + len(if_not_jmp(expr_eq(0x0f, 0), 0)) - 4, cur())
buf += gosub(0x10d5)
buf += u16(0x0017)

# --- Subroutine 3: 5-Member Dispatcher (replaces gosub 0x098d) ---
# When local[0x17] == 0 (ON): runs all 5 member subroutines normally.
# When local[0x17] != 0 (OFF): parks all seated members on resting frame (0,0) & hides yui02.el/ase00.el while desk00.el keeps animating!
members_dispatch_addr = cur()
p_disabled = len(buf)
buf += if_not_jmp(expr_eq(0x17, 0), 0)
buf += gosub(yui_sub_addr)
buf += gosub(0x0b8c)
buf += gosub(0x0bb2)
buf += gosub(0x0ee6)
buf += gosub(azusa_sub_addr)
buf += u16(0x0017)

struct.pack_into("<I", buf, p_disabled + len(if_not_jmp(expr_eq(0x17, 0), 0)) - 4, cur())
# Member animations OFF -> park Yui (hide yui02.el, restore sprite 1 UV 0,0), Ritsu UV 0,0, Tsumugi UV 0,0, hide Azusa sweat drop (sprite 7)
buf += set_vis(8, 0)
buf += set_uv_imm(1, 0, 0)
buf += set_imm(0x15, 0)
buf += set_imm(2, 0)
buf += set_uv_imm(3, 0, 0)
buf += set_imm(6, 0)
buf += set_uv_imm(4, 0, 0)
buf += set_imm(8, 0)
buf += set_vis(7, 0)
buf += set_imm(0x0a, 0)
buf += u16(0x0017)

# Hook event handler call (`16 00 03 6e 08 00 00`) -> event_sub_addr
ev_call_pos = orig_sd.index(b"\x16\x00\x03\x6e\x08\x00\x00")
struct.pack_into("<I", orig_sd, ev_call_pos + 3, event_sub_addr)

# Hook main loop member dispatcher (`16 00 03 8d 09 00 00`) -> members_dispatch_addr
disp_call_pos = orig_sd.index(b"\x16\x00\x03\x8d\x09\x00\x00")
struct.pack_into("<I", orig_sd, disp_call_pos + 3, members_dispatch_addr)

new_sd = bytearray(orig_sd) + buf
struct.pack_into("<I", new_sd, 0x08, len(new_sd))
while len(new_sd) % 8 != 0:
    new_sd.append(0)
entries[4][4] = new_sd

new_idx = bytearray(orig_idx[:data_start])
cur_off = data_start
for i, (name, e_fl, e_res, name_b, blob) in enumerate(entries):
    struct.pack_into("<IIII32s", new_idx, 0x420 + i * 48, cur_off, len(blob), e_fl, e_res, name_b)
    new_idx += blob
    cur_off += len(blob)
struct.pack_into("<I", new_idx, 0x08, len(new_idx))

patched_pe = bytearray(raw_exe)
# Suppress MascotTable.exe's duplicate green teacup system-tray icon (CreateTrayIcon @ file offset 0x42a0 = VA 0x404ea0):
# Replace 6-byte `sub esp, 0x200` (`81 ec 00 02 00 00`) with 6-byte `xor eax, eax; inc eax; ret 4` (`33 c0 40 c2 04 00`),
# touching zero .reloc entries and leaving [esi+0xa54]=0 so DeleteTrayIcon also no-ops cleanly.
assert patched_pe[0x42a0:0x42a6] == b"\x81\xec\x00\x02\x00\x00"
patched_pe[0x42a0:0x42a6] = b"\x33\xc0\x40\xc2\x04\x00"

# Localize right-click popup menu strings in .rdata (matching MascotYui..Azusa.exe; never touches window titles!)
MENU_PATCHES = [
    (0x36318, 16, b"Lock Position"),
    (0x36328, 32, b"Show Tray Icon"),
    (0x36348, 28, b"Remove From Startup"),
    (0x36364, 24, b"Add To Startup"),
    (0x3637c, 28, b"About(&A)..."),
    (0x36398, 12, b"Exit(&X)"),
]
for off, slot_sz, text in MENU_PATCHES:
    assert len(text) < slot_sz
    patched_pe[off : off + slot_sz] = text.ljust(slot_sz, b"\x00")

open(exe_path, "wb").write(patched_pe)
k32 = ctypes.windll.kernel32
k32.BeginUpdateResourceW.restype = ctypes.c_void_p
k32.BeginUpdateResourceW.argtypes = [ctypes.c_wchar_p, ctypes.c_bool]
k32.UpdateResourceW.restype = ctypes.c_bool
k32.UpdateResourceW.argtypes = [ctypes.c_void_p, ctypes.c_wchar_p, ctypes.c_void_p, ctypes.c_uint16, ctypes.c_void_p, ctypes.c_uint32]
k32.EndUpdateResourceW.restype = ctypes.c_bool
k32.EndUpdateResourceW.argtypes = [ctypes.c_void_p, ctypes.c_bool]

hu = k32.BeginUpdateResourceW(exe_path, False)
assert hu, "BeginUpdateResourceW failed"
buf_c = (ctypes.c_char * len(new_idx)).from_buffer(new_idx)
assert k32.UpdateResourceW(hu, "ARCHIVEX", ctypes.c_void_p(132), 1041, ctypes.cast(buf_c, ctypes.c_void_p), len(new_idx))
assert k32.EndUpdateResourceW(hu, False)
print(f"Patched {exe_path} ({os.path.getsize(exe_path)} B), IDX2={len(new_idx)} B")
