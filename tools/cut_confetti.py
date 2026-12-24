"""Cuts the confetti out of the first and the last drawing of the tutorial: `cut_confetti.py <folder>`.

Run once on the whole drawings (in the folder, 01_welcome_all.png and 09_letspatty_all.png); they are written back without the confetti.
Prints the places for ART in src/js/tutorial.js.
"""
import sys, json
from PIL import Image
import numpy as np
from scipy import ndimage as N
T=sys.argv[1]; out={}
for n,name,keep in (("01_welcome_all","welcome",(1,3,9,13,14)),("09_letspatty_all","letspatty",(4,8))):
    a=np.array(Image.open(f"{T}/{n}.png").convert("RGBA")); l,c=N.label(a[...,3]>8,structure=np.ones((3,3)))
    if name=="welcome":   # one piece touches the lines below it: every pixel goes to the nearer drawing
        red=(l==13)&(a[...,3]>200)&(a[...,1]<150); s,k=N.label(N.binary_dilation(red,iterations=2)); big=np.argsort(N.sum(red,s,range(1,k+1)))[::-1]+1
        top=min(range(1,k+1),key=lambda i:N.center_of_mass(s==i)[0] if (s==i).sum()>200 else 1e9)
        near=N.distance_transform_edt(~((s==top))) < N.distance_transform_edt(~((s>0)&(s!=top))); l[(l==13)&near]=c+1; c+=1
    # the faint edge of a piece goes with the piece
    i=N.distance_transform_edt(l==0,return_distances=False,return_indices=True); l=l[tuple(i)]
    rest=a.copy(); parts=[]
    for k in range(1,c+1):
        if k in keep: continue
        m=(l==k)&(a[...,3]>0); y,x=np.where(m)
        if len(x)<500: continue
        b=(x.min(),y.min(),x.max()+1,y.max()+1); p=a.copy(); p[~m]=0; parts.append((b,Image.fromarray(p).crop(b))); rest[m]=0
    Image.fromarray(rest).save(f"{T}/{n}.png",optimize=True)
    cell=max(max(p.size) for _,p in parts)+2; cell+=cell%2; strip=Image.new("RGBA",(cell*len(parts),cell)); at=[]
    for i,(b,p) in enumerate(parts):
        strip.paste(p,(i*cell+(cell-p.width)//2,(cell-p.height)//2)); at.append([round((b[0]+b[2])/4),round((b[1]+b[3])/4)])
    strip.save(f"{T}/confetti_{name}.png",optimize=True); out[name]=dict(cell=cell//2,at=at)
print(json.dumps(out))
