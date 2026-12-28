# Made-up strokes, used for the size table in docs/adr/0004-pages-are-readable-json.md.
import json,random,math,zlib,struct,time
random.seed(1)
def stroke(n):
    x,y=random.uniform(40,560),random.uniform(40,750);a=random.uniform(0,6);f=.3;o=[];az=random.uniform(30,50);al=55
    for i in range(n):
        a+=random.gauss(0,.12);v=random.uniform(.25,.45);x+=v*math.cos(a);y+=v*math.sin(a)
        f=min(1,max(0,f+random.gauss(0,.01)));az+=random.gauss(0,.2);al+=random.gauss(0,.2)
        o.append((x,y,i*4.1667,f,al,az))
    return o
S=[stroke(random.randint(20,140)) for _ in range(500)]
P=sum(map(len,S));print('points',P)
def ints(k):return [[[round(p[0]*k) for p in s],[round(p[1]*k) for p in s],[round(p[2]) for p in s],[round(p[3]*1000) for p in s],[round(p[4]) for p in s],[round(p[5]) for p in s]] for s in S]
d=lambda c:[c[0]]+[b-a for a,b in zip(c,c[1:])]
for k in(100,1000):
  I=ints(k)
  for n,v in(('abs',I),('delta',[[d(c) for c in s] for s in I])):
    j=json.dumps(v,separators=(',',':')).encode();t=time.time();json.loads(j);t=time.time()-t
    print(k,n,len(j)//1000,'KB; deflated',len(zlib.compress(j))//1000,'KB; parse ms',round(t*1000,1))
b=b''.join(struct.pack('<6f',*p) for s in S for p in s);print('f32',len(b)//1000,'deflated',len(zlib.compress(b))//1000)
