#!/usr/bin/env python3
"""Verify every hook RVA, expected prologue, and direct-call target in src/game.rs
against GTA VI 1.0.2.1 (game_scarlett_master.exe).

Usage:
    python3 verify_binary.py [/path/to/game_scarlett_master.exe]
    GTAVI_EXE=/path/to/game_scarlett_master.exe python3 verify_binary.py
"""

import os
import struct
import sys
import pefile

DEFAULT_EXE = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "game", "game_scarlett_master.exe")
EXE = sys.argv[1] if len(sys.argv) > 1 else os.environ.get("GTAVI_EXE", DEFAULT_EXE)
EXPECTED_TS = 1794606036

if not os.path.isfile(EXE):
    print(f"ERROR: game_scarlett_master.exe not found at: {EXE}")
    print("Pass the path as an argument or set GTAVI_EXE=/path/to/game_scarlett_master.exe")
    sys.exit(2)

CHECKS = [
    ("GuidToPed", 0x0526E340, bytes([
        0x56, 0x48, 0x83, 0xEC, 0x20, 0xE8, 0x86, 0x8F, 0x1C, 0xFB, 0x48, 0x85, 0xC0,
    ])),
    ("ReportCrime", 0x01DD72B0, bytes([
        0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x30,
    ])),
    ("CWantedIncident::CanSpawnNow", 0x02F482D0, bytes([
        0x56, 0x57, 0x48, 0x83, 0xEC, 0x38,
    ])),
    ("CDispatchService::SpawnNewResourcesForIncident", 0x02F387F0, bytes([
        0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54,
        0x56, 0x57, 0x55, 0x53,
    ])),
    ("Incident_TriggerDispatch", 0x05BB9D70, bytes([
        0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x53, 0x48,
        0x83, 0xEC, 0x50,
    ])),
    ("DT2_DT8_SpawnForExistingOrder", 0x02F4FF70, bytes([
        0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54,
        0x56, 0x57, 0x55, 0x53,
    ])),
]

# Leaf functions (no stack frame -> no .pdata entry on Win64 ABI; verify exact bytes instead)
LEAF_CHECKS = [
    ("PedHasLawEcsC4A", 0x04FD55E0, bytes([
        0x89, 0xC8, 0x25, 0x00, 0x00, 0x3E, 0x00, 0x3D, 0x00, 0x00, 0x06, 0x00,
    ])),
    ("PedHasLawEcsC40", 0x050EA240, bytes([
        0x89, 0xC8, 0x25, 0x00, 0x00, 0x3E, 0x00, 0x3D, 0x00, 0x00, 0x06, 0x00,
    ])),
    ("GetPedLifecycleState", 0x04E23950, bytes([
        0x81, 0xE1, 0xFF, 0xFF, 0x01, 0x00, 0x81, 0xF9, 0xFF, 0xFF, 0x01, 0x00,
        0x74, 0x0C, 0x48, 0x8B, 0x05, 0x73, 0xF8, 0xE0, 0x02, 0x0F, 0xB6, 0x04, 0x08,
    ])),
    ("GetPedIntelligence", 0x04DA10F0, bytes([
        0x89, 0xC8, 0x25, 0x00, 0x00, 0x3E, 0x00, 0x3D, 0x00, 0x00, 0x06, 0x00,
        0x75, 0x3A, 0x81, 0xE1, 0xFF, 0xFF, 0x01, 0x00, 0x0F, 0xAF, 0x0D, 0xC1,
        0xDD, 0xE1, 0x05, 0x48, 0x8B, 0x05, 0xC6, 0xDD, 0xE1, 0x05, 0x83, 0xC1, 0x46,
    ])),
    ("GetIncidentById", 0x01397390, bytes([
        0x56, 0x57, 0x48, 0x8B, 0x15, 0x1F, 0x5B, 0xC9, 0x08, 0x44, 0x8B, 0x42,
        0x0C, 0x45, 0x85, 0xC0, 0x7E, 0x3C, 0x4C, 0x8B, 0x0A, 0x45,
    ])),
    ("GetLawClockMs", 0x04FD53C0, bytes([
        0x8B, 0x05, 0xAE, 0xFD, 0x97, 0x05, 0xC3,
    ])),
    ("GetIncidentTracker", 0x01637720, bytes([
        0x8B, 0x91, 0x18, 0xAC, 0x00, 0x00, 0x48, 0x81, 0xFA, 0xFF, 0xFF, 0x01,
        0x00, 0x74, 0x38, 0x48, 0x8B, 0x0D, 0xAA, 0xC5, 0x30, 0x09, 0x89, 0xD0,
        0x25, 0xFF, 0xFF,
    ])),
    ("CCrime::GetPosition", 0x010A9E50, bytes([
        0xC5, 0xF8, 0x28, 0x81, 0x40, 0x01, 0x00, 0x00, 0x48, 0x89, 0xD0, 0xC5,
        0xF8, 0x29, 0x02, 0xC3,
    ])),
]

# Non-leaf direct-called ECS helper RVAs (verify .pdata function entries)
FUNC_ENTRIES = [
    ("PedHasLawEcsAlt", 0x052CBAD0),
    ("LawMgrInitPedA", 0x05D0E400),
    ("LawMgrInitPedB", 0x05DC3530),
    ("PedAttachEcsComponent", 0x01742AA0),
]

pe = pefile.PE(EXE, fast_load=True)
ts = pe.FILE_HEADER.TimeDateStamp
if ts != EXPECTED_TS:
    print(f"FAIL: PE timestamp {ts} != expected {EXPECTED_TS}")
    sys.exit(1)
print(f"OK: PE timestamp matches GTA VI 1.0.2.1 ({ts})")

pdata = [s for s in pe.sections if s.Name.startswith(b".pdata")][0].get_data()
func_starts = set()
for i in range(0, len(pdata) - 12, 12):
    b, e, _ = struct.unpack_from("<III", pdata, i)
    if b == 0 and e == 0:
        break
    func_starts.add(b)

ok = True
with open(EXE, "rb") as f:
    for name, rva, expected in CHECKS:
        off = pe.get_offset_from_rva(rva)
        f.seek(off)
        actual = f.read(len(expected))
        in_pdata = rva in func_starts
        if actual != expected or not in_pdata:
            print(f"FAIL: {name} (+{rva:#x}): bytes_match={actual == expected}, pdata_entry={in_pdata}")
            print(f"  expected: {expected.hex(' ')}")
            print(f"  actual:   {actual.hex(' ')}")
            ok = False
        else:
            print(f"OK: {name} (+{rva:#x}, {len(expected)} bytes verified, .pdata entry confirmed)")

    for name, rva, expected in LEAF_CHECKS:
        off = pe.get_offset_from_rva(rva)
        f.seek(off)
        actual = f.read(len(expected))
        if actual != expected:
            print(f"FAIL: {name} (+{rva:#x}): leaf bytes mismatch")
            print(f"  expected: {expected.hex(' ')}")
            print(f"  actual:   {actual.hex(' ')}")
            ok = False
        else:
            print(f"OK: {name} (+{rva:#x}, {len(expected)} leaf bytes verified)")

for name, rva in FUNC_ENTRIES:
    in_pdata = rva in func_starts
    if not in_pdata:
        print(f"FAIL: {name} (+{rva:#x}) is NOT a .pdata function start!")
        ok = False
    else:
        print(f"OK: {name} (+{rva:#x}, .pdata entry confirmed)")

if not ok:
    sys.exit(1)
print("ALL BINARY CHECKS PASSED!")
