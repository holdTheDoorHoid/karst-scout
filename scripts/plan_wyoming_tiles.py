import csv, re, math, sys
from pyproj import Transformer
boxes={ # name: (lon0,lat0,lon1,lat1)
 "bighorns":(-108.3,43.8,-106.7,45.01),
 "pryors":(-108.7,44.85,-107.9,45.01),
 "bearlodge":(-104.65,44.25,-104.05,44.8),
 "blackhills_wy":(-104.25,43.85,-104.04,44.6),
 "windriver":(-109.9,42.55,-108.4,43.6),
 "laramie":(-105.7,41.0,-104.85,42.7),
 "casper_mtn":(-106.6,42.65,-106.1,42.85),
}
year=lambda p:int(re.search(r"(20\d\d)",p)[1]) if re.search(r"(20\d\d)",p) else 2000
zone_of=lambda p,k:(12 if "GrandTeton" in p else 13) if "one_meter" in k else int(re.search(r"USGS_1M_(\d+)_",k)[1])
T={z:Transformer.from_crs(26900+z,4326,always_xy=True) for z in (12,13)}
best={}
for r in csv.DictReader(open(sys.argv[1])):
    z=zone_of(r["project"],r["key"]); x,y=int(r["x"]),int(r["y"])
    lon,lat=T[z].transform(x*1e4+5e3,y*1e4-5e3)
    hit=[n for n,(a,b,c,d) in boxes.items() if a<=lon<=c and b<=lat<=d]
    if not hit: continue
    k=(z,x,y)
    if k not in best or year(r["project"])>year(best[k][0]["project"]): best[k]=(r,z,hit[0],lon,lat)
# drop cross-zone duplicates: if a zone-12 and zone-13 tile centre within 7 km, keep zone 13
items=list(best.values())
keep=[]
for it in items:
    if it[1]==12 and any(o[1]==13 and math.hypot((o[3]-it[3])*80,(o[4]-it[4])*111)<7 for o in items): continue
    keep.append(it)
order=["bighorns","bearlodge","blackhills_wy","pryors","windriver","laramie","casper_mtn"]
keep.sort(key=lambda it:(order.index(it[2]),it[4]*-1))
w=csv.writer(open(sys.argv[2],"w")); w.writerow(["project","x","y","size","key"])
e=open(sys.argv[3],"w"); 
from collections import Counter
for r,z,n,_,_ in keep:
    w.writerow([r[c] for c in ["project","x","y","size","key"]]); e.write("%s,%d\n"%(r["key"],26900+z))
print(len(keep), Counter(it[2] for it in keep), Counter(it[0]["project"] for it in keep), sum(int(it[0]["size"]) for it in keep)/1e9,"GB")
