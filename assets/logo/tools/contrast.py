def lin(c):
    c/=255
    return c/12.92 if c<=0.03928 else ((c+0.055)/1.055)**2.4
def L(h):
    h=h.lstrip('#'); r,g,b=[int(h[i:i+2],16) for i in (0,2,4)]
    return 0.2126*lin(r)+0.7152*lin(g)+0.0722*lin(b)
def cr(a,b):
    la,lb=L(a),L(b)
    if la<lb: la,lb=lb,la
    return (la+0.05)/(lb+0.05)
def blend(fg,bg,a):
    f=fg.lstrip('#');b=bg.lstrip('#')
    return '#'+''.join('%02X'%round(int(f[i:i+2],16)*a+int(b[i:i+2],16)*(1-a)) for i in (0,2,4))
import sys,json
bgs={'panel #1A1E25':'#1A1E25','editor #16191F':'#16191F','black #000000':'#000000','grey #2B2B2B':'#2B2B2B'}
P=json.loads(sys.argv[1])
for bn,bg in bgs.items():
    print(bn)
    for k,v in P.items():
        if k=='mesh': v=blend(P['navy'],bg,.55)
        print('  %-6s %s %.2f'%(k,v,cr(v,bg)))
print('text S0 (ink on node card): surf on navy %.2f ; surf on blue %.2f'%(cr(P['surf'],P['navy']),cr(P['surf'],P['blue'])))
