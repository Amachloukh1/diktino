# Erzeugt Ersatzbilder fuer frontend/public und src/app/favicon.ico
import cairosvg, io
from PIL import Image, ImageDraw, ImageFont
import os; B=os.path.dirname(os.path.abspath(__file__))+'/'; W=B+'web/'
def r(s, f=None):
    f = f or ('icon-small.svg' if s<=32 else 'icon.svg')
    return Image.open(io.BytesIO(cairosvg.svg2png(url=B+f,output_width=s,output_height=s))).convert('RGBA')
r(128).save(W+'icon_128x128.png')
r(500).save(W+'logo-collapsed.png')
fi=[r(s) for s in [16,32,48,256]]
fi[-1].save(W+'favicon.ico',format='ICO',sizes=[(s,s) for s in [16,32,48,256]],append_images=fi[:-1])
# Wortmarke 845x295: Symbol + "Diktino"
L=Image.new('RGBA',(845,295),(0,0,0,0)); L.alpha_composite(r(215),(20,40))
d=ImageDraw.Draw(L); F='/usr/share/fonts/opentype/inter/Inter-'
d.text((275,88),'Diktino',font=ImageFont.truetype(F+'Bold.otf',120),fill='#4F46E5')
L.save(W+'logo.png')
