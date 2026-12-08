"""Python twin of `ccq-queue dump-grid PROFILE STEP` (needs the ccq package on PYTHONPATH):
python3 gen_grid.py PROFILE STEP"""
import hashlib, sys
from ccq.refill import grid, _jid, phys_key, est_hours
from ccq.plan import scatter_cost
profile, step = sys.argv[1], int(sys.argv[2])
for idx, (pri, spec) in enumerate(grid(profile)):
    if idx % step:
        continue
    fits = scatter_cost(spec)[0] <= spec.get("max_cells", 6e7) if spec["kind"] in ("sphere3d", "spheroid3d") else True
    print(f"{pri}\t{_jid(spec)}\t{hashlib.sha1(phys_key(spec).encode()).hexdigest()[:12]}\t{est_hours(spec)!r}\t{int(fits)}")
