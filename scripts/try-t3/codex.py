# The real Codex, with its account and limits answers filled in (no account here).
import subprocess,sys,json,threading,time,os
real=["node", os.environ["REAL_CODEX"]]
if "app-server" not in sys.argv: sys.exit(subprocess.call(real+sys.argv[1:]))
p=subprocess.Popen(real+sys.argv[1:],stdin=subprocess.PIPE,stdout=subprocess.PIPE,bufsize=0)
ids={}
def up():
    for l in sys.stdin.buffer:
        try:
            m=json.loads(l)
            if "id" in m and "method" in m: ids[m["id"]]=m["method"]
        except Exception: pass
        p.stdin.write(l); p.stdin.flush()
    p.stdin.close()
threading.Thread(target=up,daemon=True).start()
for l in p.stdout:
    try:
        m=json.loads(l); w=ids.pop(m.get("id"),None) if "method" not in m else None
        now=int(time.time())
        lim={"limitId":"codex","limitName":None,"primary":{"usedPercent":41,"windowDurationMins":300,"resetsAt":now+7200},"secondary":{"usedPercent":63,"windowDurationMins":10080,"resetsAt":now+200000},"credits":None,"planType":"plus","rateLimitReachedType":None}
        r={"account/read":{"account":{"type":"chatgpt","email":"alex@example.com","planType":"plus"},"requiresOpenaiAuth":True},"account/rateLimits/read":{"rateLimits":lim,"rateLimitsByLimitId":{"codex":lim}}}.get(w)
        if r: l=json.dumps({"id":m["id"],"result":r}).encode()+b"\n"
    except Exception: pass
    sys.stdout.buffer.write(l); sys.stdout.buffer.flush()
os._exit(0)
