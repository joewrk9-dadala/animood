"""Generate original transparent APNG test stickers with Pillow."""
import subprocess, tempfile
from PIL import Image, ImageDraw
from math import sin, cos, tau

ink = '#292139'
colors = ['#ffca47','#ff96b1','#91dec1','#b8a1ff','#98d5ff','#ffab71']
def frame(i,t):
    im=Image.new('RGBA',(512,512))
    d=ImageDraw.Draw(im)
    color=colors[i%6]
    y=268-round(35*sin(t+i))
    x=256
    def dot(a,b,r,c=ink):
        d.ellipse((a-r,b-r,a+r,b+r),c)
    def heart(a,b,r,c):
        d.polygon([(a+int(r*sin(p/20)**3), b-int(r*(13*cos(p/20)-5*cos(p/10)-2*cos(3*p/20)-cos(p/5))/16)) for p in range(127)],c)
    def arc(a,b,r,start,end):
        d.arc((a-r,b-r,a+r,b+r),start,end,ink,16)
    shape=i%4
    if shape==0:
        for side in [-1,1]:
            a=x+side*107
            dot(a,y-105,65)
            dot(a,y-105,54,color)
            dot(a,y-105,30,'#fa8467')
    if shape==1:
        for j in range(8):
            a=x+round(121*cos(j*tau/8+t/8))
            b=y+round(121*sin(j*tau/8+t/8))
            dot(a,b,82)
        for j in range(8):
            dot(x+round(121*cos(j*tau/8+t/8)),y+round(121*sin(j*tau/8+t/8)),71,color)
    if shape==2:
        d.rounded_rectangle((76,y-150,436,y+162),85,color,ink,12)
        d.line((256,y-145,256,y-190),ink,12)
        dot(x,y-190,28)
        dot(x,y-190,17,'#ff7390')
    else:
        r=[166,136,0,181][shape]
        dot(x,y,r)
        dot(x,y,r-11,'#fff1b0' if shape==1 else color)
    for s in [-1,1]:
        a=x+62*s
        b=y-17
        d.ellipse((a+s*33-24,y+14,a+s*33+24,y+40),'#ff7988')
        if i in [1,10]: heart(a,b,38,'#e93265')
        elif i in [0,5,9] or (s==1 and i==7):arc(a,b+14,31,190,350)
        elif i in [3,8]: arc(a,b-15,32,10,170)
        else:
            dot(a,b,21)
            dot(a+5,b-6,7,'white')
        if i==8:dot(a,y+43+round(29*sin(t)),18,'#57abff')
    if i in [2,3,11]:dot(x,y+38,24+int(6*sin(t)))
    elif i in [0,4,7,10]:
        d.chord((209,y-23,303,y+78),0,180,ink)
        d.ellipse((234,y+46,278,y+68),'#fa798a')
    else:arc(x,y+4,42,20,160)
    return im.rotate(6*sin(t+i),resample=Image.Resampling.BICUBIC).resize((160,160),Image.Resampling.LANCZOS)

with tempfile.TemporaryDirectory() as tmp:
    for i in range(12):
        frames=[frame(i,tau*j/16) for j in range(16)]
        frames[0].save(f'{tmp}/{i}.png',save_all=True,append_images=frames[1:],duration=80,loop=0)
    subprocess.run(['sh','scripts/gifs.sh',tmp],check=True)
