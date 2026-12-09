import cairosvg, io, os
from PIL import Image
import os; B=os.path.dirname(os.path.abspath(__file__))+'/'; T=B+'tauri-icons/'
def r(s, f=None):
    f = f or ('icon-small.svg' if s<=32 else 'icon.svg')
    return Image.open(io.BytesIO(cairosvg.svg2png(url=B+f,output_width=s,output_height=s))).convert('RGBA')
for s in [16,24,32,48,64,128,256,512,1024]:
    r(s).save(B+f'icon-{s}.png')
for s in [16,24,32,48,64]:
    r(s,'tray.svg').save(B+f'tray-{s}.png'); r(s,'tray-dark.svg').save(B+f'tray-dark-{s}.png')
pngs={'128x128.png':128,'128x128@2x.png':256,'32x32.png':32,'StoreLogo.png':50,'icon.png':1024,
 'icon_128x128.png':128,'icon_128x128@2x.png':256,'icon_16x16.png':16,'icon_16x16@2x.png':32,
 'icon_256x256.png':256,'icon_256x256@2x.png':512,'icon_32x32.png':32,'icon_32x32@2x.png':64,
 'icon_512x512.png':512,'icon_512x512@2x.png':1024}
for n in [30,44,71,89,107,142,150,284,310]: pngs[f'Square{n}x{n}Logo.png']=n
for f,s in pngs.items(): r(s).save(T+f)
ico=[16,24,32,48,64,128,256]
imgs=[r(s) for s in ico]
for f in ['icon.ico','app_icon.ico']:
    imgs[-1].save(T+f,format='ICO',sizes=[(s,s) for s in ico],append_images=imgs[:-1])
icns=[r(s) for s in [16,32,64,128,256,512,1024]]
for f in ['icon.icns','app_icon.icns']:
    icns[-1].save(T+f,format='ICNS',append_images=icns[:-1])
# tray ico for convenience
t=[r(s,'tray.svg') for s in [16,24,32,48]]; t[-1].save(B+'tray.ico',sizes=[(s,s) for s in [16,24,32,48]],append_images=t[:-1])
t=[r(s,'tray-dark.svg') for s in [16,24,32,48]]; t[-1].save(B+'tray-dark.ico',sizes=[(s,s) for s in [16,24,32,48]],append_images=t[:-1])
