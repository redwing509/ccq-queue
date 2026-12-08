"""Make the queue goldens from the original Python: python3 gen_queue.py OUTDIR (ccq on PYTHONPATH)."""
import json, os, shutil, subprocess, sys
out = sys.argv[1]
root = os.path.join(out, "root")
shutil.rmtree(out, ignore_errors=True)
for d in ("pending", "running", "done", "failed"):
    os.makedirs(os.path.join(root, "queue", d))
json.dump({"profile": "box", "slots": 3}, open(os.path.join(root, "config.json"), "w"))
json.dump({"paused": False, "pause_reason": None, "time": "2026-12-07 12:00:00 PST",
           "running": [{"job": "30-mc_uncertainty_x.json", "pid": 1, "elapsed_s": 2}]},
          open(os.path.join(root, "status.json"), "w"), indent=1)
from ccq.refill import refill
print(refill(root, "box", 5), refill(root, "box", 7), refill(root, "box", 0))
# a finished job whose id is NOT in the grid but whose physics equals a grid entry: not requeued
names = sorted(os.listdir(os.path.join(root, "queue", "pending")))
os.rename(os.path.join(root, "queue", "pending", names[0]), os.path.join(root, "queue", "done", names[0]))
print(refill(root, "box", 3))
r = subprocess.run([sys.executable, "-m", "ccq.qstat", root], capture_output=True, text=True, check=True)
open(os.path.join(out, "qstat.txt"), "w").write(r.stdout)
