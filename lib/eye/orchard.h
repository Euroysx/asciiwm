typedef struct {
    V3 c;
    float a;
} OrcWash;
static struct {
    OrcWash *layer;
    int w, h;
    float dx, dy, ox, oy, aa, lean, cut, rise, flare, wind;
    Point fruit;
} orc;
static V3 orc_rgb(float r, float g, float b) { return (V3){r,g,b}; }
static V3 orc_tint(V3 a, float m) { return orc_rgb(a.x*m,a.y*m,a.z*m); }
static V3 orc_blend(V3 a, V3 b, float t) { return add3(orc_tint(a,1-t),b,t); }
static Point orc_at(Point a, float x, float y) { return P(a.x+x,a.y+y); }
static Point orc_curve(Point a, Point b, Point c, Point d, float t) {
    Point m = lerp(b,c,t);
    return lerp(lerp(lerp(a,b,t),m,t),lerp(m,lerp(c,d,t),t),t);
}
static void orc_paint(int i, int j, V3 c, float a) {
    OrcWash *p = orc.layer + j*orc.w + i;
    p->c = orc_blend(p->c,c,a);
    p->a += (1-p->a)*a;
}
static int orc_i(float x) { return (int)((x-orc.ox)/orc.dx); }
static int orc_j(float y) { return (int)((y-orc.oy)/orc.dy); }
static void orc_stroke(Point a, Point b, float r, float s, V3 col, float opacity) {
    float dx = b.x-a.x, dy = b.y-a.y, inv = 1/(dx*dx+dy*dy+.0001f), f = orc.aa;
    float pad = fmaxf(r,s)+f;
    int i0 = MAX(0,orc_i(fminf(a.x,b.x)-pad)), i1 = MIN(orc.w-1,orc_i(fmaxf(a.x,b.x)+pad)+1);
    int j0 = MAX(0,orc_j(fminf(a.y,b.y)-pad)), j1 = MIN(orc.h-1,orc_j(fmaxf(a.y,b.y)+pad)+1);
    for (int j=j0; j<=j1; ++j) {
        float y = j*orc.dy+orc.oy-a.y;
        for (int i=i0; i<=i1; ++i) {
            float x = i*orc.dx+orc.ox-a.x, t = sat((dx*x+dy*y)*inv), radius = mixf(r,s,t);
            float u = x-dx*t, v = y-dy*t, d2 = u*u+v*v;
            if (d2 >= sq(radius+f)) continue;
            float dist = sqrtf(d2), cover = sat((radius+f-dist)/fminf(2*f,radius+f));
            float n = 1/(radius+.25f*f), z = sqrtf(sat(1-d2*n*n));
            float k = .39f + .64f*z - (.20f*u+.39f*v)*n + .18f*sq(sq(z));
            orc_paint(i,j,orc_tint(col,k),cover*opacity);
        }
    }
}
static void orc_arc(Point a, Point b, Point c, Point d, float r, float s, V3 col, float opacity, int steps) {
    Point prev = a;
    for (int k=1;k<=steps;++k) {
        float t = k/(float)steps;
        Point cur = orc_curve(a,b,c,d,t);
        orc_stroke(prev,cur,mixf(r,s,(k-1)/(float)steps),mixf(r,s,t),col,opacity);
        prev = cur;
    }
}
static void orc_leaf(Point a, float angle, float len, float wide, float bend, V3 col, float opacity) {
    float cs = cosf(angle), sn = sinf(angle), f = orc.aa;
    Point b = orc_at(a,len*cs,len*sn);
    float pad = wide+fabsf(bend)+f;
    int x0 = MAX(0,orc_i(fminf(a.x,b.x)-pad)), x1 = MIN(orc.w-1,orc_i(fmaxf(a.x,b.x)+pad)+1);
    int y0 = MAX(0,orc_j(fminf(a.y,b.y)-pad)), y1 = MIN(orc.h-1,orc_j(fmaxf(a.y,b.y)+pad)+1);
    for (int j=y0; j<=y1; ++j) {
        float y = j*orc.dy+orc.oy-a.y;
        for (int i=x0; i<=x1; ++i) {
            float x = i*orc.dx+orc.ox-a.x, t = (x*cs+y*sn)/len;
            if (t<=0 || t>=1) continue;
            float q = 4*t*(1-t), w = wide*q*(1.20f-.40f*t), v = y*cs-x*sn-q*bend;
            if (fabsf(v)>w+f) continue;
            float k = (v<0 ? 1.07f : .62f)+.42f*t+.34f*sat(1-fabsf(v)*.72f);
            orc_paint(i,j,orc_tint(col,k),opacity*sat((w+f-fabsf(v))/(2*f)));
        }
    }
}
static void orc_spray(Point base, int side, float angle, float len, float light, uint32_t id, int depth, float bloom) {
    float a = angle+.09f*orc.wind, cs = side*cosf(a), sn = sinf(a);
    Point p = orc_at(base,len*cs,len*sn);
    float bow = len*(rand1(id+9)-.50f)*.53f;
    Point m = orc_at(lerp(base,p,.47f),-bow*sn,bow*cs);
    V3 bark = orc_tint(orc_rgb(.70f,.60f,.40f),light);
    orc_stroke(base,m,1.25f+depth*1.12f,1.1f+depth*.98f,bark,bloom);
    orc_stroke(m,p,.9f+depth*.72f,.7f+depth*.45f,bark,bloom);
    if (depth>0) {
        for (int k=0;k<3;k++) {
            float b = a+(k-1)*.84f+(rand1(id+20+k)-.5f)*.66f;
            orc_spray(k==2 ? m : p,side,b,len*(.46f+.31f*rand1(id+k+4)),light*(.72f+.45f*rand1(id+k+61)),id*37+k,depth-1,bloom);
        }
    } else {
        for (int k=0;k<4;k++) {
            uint32_t key = id*79+7*k;
            float b = a+(k%2?1:-1)*(.38f+1.05f*rand1(key)), l = 17+29*rand1(key+1);
            float hue = rand1(id+41)*.54f + rand1(key+2)*.46f;
            V3 col = orc_blend(orc_rgb(.052f,.59f,.47f),orc_rgb(.79f,.91f,.30f),hue*hue);
            float k0 = light*(.59f+.86f*rand1(key+3))*(1.04f-.36f*sinf(b));
            orc_leaf(lerp(m,p,k*.33f),side>0?b:LG_PI-b,l,l*(.14f+.10f*rand1(key+5)),(rand1(key+4)-.50f)*l*.39f,orc_tint(col,k0),bloom);
        }
        if (rand1(id+31)>.82f) {
            V3 milk = orc_rgb(1.19f,1.01f,.69f);
            orc_stroke(p,p,3.8f,3.8f,milk,bloom);
            orc_stroke(orc_at(p,6,-5),orc_at(p,7,-5),2,2,milk,bloom);
        }
    }
}
static void orc_bough(Point a, Point b, Point c, Point d, float radius, int side, uint32_t id, float bloom, int sprays) {
    Point prev = a;
    float r = radius;
    for (int k=1;k<=20;k++) {
        float t = k*.05f;
        Point p = orc_curve(a,b,c,d,t);
        p.y += (2.8f*sinf(t*16+id)+1.6f*sinf(t*30+id))*4*t*(1-t);
        float s = mixf(radius,3.4f,t)*(1+.09f*sinf(k*1.63f));
        V3 col = orc_blend(orc_rgb(1.14f,1.02f,.86f),orc_rgb(.85f,.61f,.34f),t);
        orc_stroke(prev,p,r,s,col,bloom);
        prev = p;
        r = s;
    }
    for (int n=0;n<sprays;n++) {
        float t = .57f+.43f*(n+.3f)/(sprays-.7f);
        Point base = orc_curve(a,b,c,d,t);
        float ang = n%2 ? -.22f : -1.18f;
        ang += (rand1(id+n+17)-.5f)*.8f;
        float len = (46+31*rand1(id+n+60))*mixf(.60f,1,bloom);
        len = fminf(len,(base.y-75)*.44f);
        orc_spray(base,side,ang,len,.69f+.48f*rand1(id+n+89),id*19+n,2,bloom);
    }
}
static void orc_root(Point a, int side, float len, float drop, float r, float light, uint32_t id, int depth) {
    Point prev = a;
    float s = r;
    for (int k=1;k<=11;k++) {
        float t = k/11.f;
        float wave = sinf(t*9+id%61)*9+sinf(21*t+id%41)*4;
        Point p = P(a.x+side*(len*t+wave*t),a.y+drop*t+wave*4*t*(1-t));
        float q = .7f+r*(1-t)*(.96f-.58f*t);
        V3 col = orc_tint(orc_rgb(.94f,.74f,.51f),light*(1-.35f*t));
        orc_stroke(prev,p,s,q,col,1);
        if (depth>0 && (k==2 || k==5 || k==8)) {
            float dy = (22+52*rand1(id+k))*fminf(1,(962-p.y)/74);
            orc_root(p,side,len*(.19f+.38f*rand1(id+k+8)),dy,q*.56f,light*.91f,id*13+k,depth-1);
        }
        prev = p;
        s = q;
    }
}
static float orc_axis(float y) { return sinf(.018f*y)*6+orc.lean*(735-y)*.052f; }
static void orc_spine(void) {
    for (int side=-1;side<=1;side+=2)
        for (int k=0;k<5;k++) {
            float len = 44+(k+rand1(58+side+k))*82;
            orc_root(P(0,748+5*k),side,len,196-35*k,17-1.35f*k,1.16f,k*7+side+2,2);
        }
    V3 ivory = orc_rgb(1,.92f,.77f);
    for (int i=0;i<22;i++) {
        float y = 750-i*22, x = orc_axis(y), top = step3(orc.cut+10,orc.cut-92,y);
        Point m = P(x,y), n = P(orc_axis(y-22),y-22);
        orc_stroke(m,n,18+4*top,17+5*top,orc_tint(ivory,.52f+.28f*top),1);
        for (int side=-1;side<=1;side+=2) {
            Point tip = orc_at(m,side*(31+4*rand1(i*2+side+1)),-5);
            orc_stroke(m,tip,10,5,orc_tint(ivory,.77f),1-top);
        }
        orc_stroke(orc_at(m,-2,2),orc_at(m,-3,-7),12,10,ivory,1-top);
        orc_stroke(orc_at(m,-11,5),orc_at(m,9,4),4,4,orc_tint(ivory,.90f),1-top);
    }
}
static void orc_ribs(int side, float cut, bool front) {
    static const float width[] = {94,118,143,170,192,205,213,207,184,148};
    for (int i=9;i>=0;i--) {
        float y = 291+41*i, x = orc_axis(y), w = width[i];
        float grow = step3(y-15,y+43,cut);
        if (grow>=1) continue;
        float open = step3(4,9,i), end = 26+open*82, slope = side*orc.lean*18;
        Point a = P(x+side*17,y), b = P(x+side*w*.46f,y-24), c = P(x+side*w,y-29+slope);
        Point d = P(x+side*w,y+18+slope-65*grow);
        if (front) {
            a = d;
            b = P(x+side*(w+2+grow*27),y+78+slope-134*grow);
            c = P(x+side*mixf(.64f*w,w+93,grow),y+80+slope-177*grow+open*36);
            d = P(x+side*mixf(end,w+171,grow),y+3+64*open+slope*.4f-118*grow);
        }
        Point prev = a;
        float r = front ? 10.8f : 8.2f;
        for (int k=1;k<=19;k++) {
            float t = k/19.f;
            Point p = orc_curve(a,b,c,d,t);
            float f = front ? 1.01f+.09f*sinf(4*t)-.07f*t : .29f+.51f*t*t*t;
            float s = front ? 11.8f+(.8f-6*open-6*grow)*t-1.5f*sinf(t*LG_PI) : 8.2f-2*sinf(t*LG_PI)+2.6f*t;
            V3 col = orc_blend(orc_rgb(.58f,.50f,.42f),orc_rgb(1.13f,1.05f,.91f),step3(.22f,.97f,f));
            orc_stroke(prev,p,r,s,orc_tint(col,f),1-step3(.66f,1,grow));
            prev = p;
            r = s;
        }
        if (front && grow>.05f) orc_spray(d,side,-.49f,41*grow,.96f,900+i*7+side,1,grow*(1-step3(.65f,1,grow)));
    }
}
static void orc_tree(void) {
    Point trunk = P(orc_axis(288),288);
    orc_bough(trunk,P(-60,220),P(45+orc.lean*54,158),P(-39+orc.lean*79,123),19,-1,349,1,5);
    orc_bough(trunk,P(34,174),P(88+orc.lean*54,205),P(96+orc.lean*79,126),15,1,276,1,4);
    static const float limbs[][6] = {
        {102,-47,161,-8,298,154}, {75,-93,306,-14,417,207}, {126,-115,257,36,348,253},
        {55,-120,261,8,437,317}, {119,-98,373,7,462,341}, {148,-83,254,50,429,392}, {199,-128,340,28,442,439}
    };
    for (int side=-1;side<=1;side+=2) {
        float cut = orc.cut+side*orc.lean*98;
        orc_bough(trunk,orc_at(trunk,side*99,-19),P(side*159+orc.lean*56,171),P(side*180+orc.lean*68,144+side*19),13,side,77+side,1,4);
        orc_bough(trunk,orc_at(trunk,side*121,-4),P(side*147,144+side*25),P(side*391+orc.lean*40,220+side*32),12,side,128+side,1,5);
        for (int k=0;k<7;k++) {
            float y = 291+41*k, bloom = step3(y-7,y+53,cut);
            if (bloom<=0) continue;
            const float *l=limbs[k];
            Point a = P(orc_axis(y),y), b = orc_at(a,side*l[0],l[1]+side*27);
            Point c = P(side*l[2],y+l[3]-side*39), d = P(side*l[4]+orc.lean*38,l[5]+side*35*sinf(k*4+1));
            orc_bough(a,b,c,d,10.2f,side,247+k*41+side,bloom,4);
        }
        Point base=P(orc_axis(cut-8),cut-8), tip=P(side*(350+17*orc.lean)+4,cut-51);
        orc_bough(base,orc_at(base,side*132,-91),orc_at(tip,-side*129,38),tip,11,side,334+side,1,3);
    }
}
static void orc_pear(float action) {
    Point p = orc.fruit;
    float scale = 1-step3(.57f,.76f,action)+step3(.80f,1,action);
    float angle = -.16f+.68f*sinf(orc.rise*4.5f)*(1-step3(.70f,.80f,action));
    float cs = cosf(angle), sn = sinf(angle);
    if (scale>.005f) {
        Point stem = orc_at(p,scale*(sn*56+4),-cs*56*scale);
        Point end = orc_at(p,scale*(sn*99+19),-cs*99*scale);
        orc_arc(stem,orc_at(stem,5,-25*scale),orc_at(end,-10,9*scale),end,4*scale,2*scale,orc_rgb(1,.73f,.20f),1,5);
        orc_leaf(lerp(stem,end,.47f),angle-2.98f,55*scale,13*scale,-11*scale,orc_rgb(.70f,.88f,.19f),1);
        int i0 = MAX(0,orc_i(p.x-77)), i1 = MIN(orc.w-1,orc_i(p.x+77));
        int j0 = MAX(0,orc_j(p.y-77)), j1 = MIN(orc.h-1,orc_j(p.y+77));
        for (int j=j0;j<=j1;j++) for (int i=i0;i<=i1;i++) {
            float x = (i*orc.dx+orc.ox-p.x)/scale, y = (j*orc.dy+orc.oy-p.y)/scale;
            float u = x*cs+y*sn, v = (y*cs-x*sn)/61;
            float w = 45*(.44f+.65f*step3(-.78f,.53f,v));
            float d = sq(u/w)+sq(v);
            if (d>=1) continue;
            float z = sqrtf(1-d), light = .57f*z-.35f*u/w-.26f*v;
            float glint = expf(-sq((u+16)/8)-sq((v-.09f)*3.1f));
            V3 gold = orc_rgb(1.16f+.26f*light+glint,.52f+.65f*light+.73f*glint,.015f+.15f*light+.64f*glint);
            orc_paint(i,j,gold,1);
        }
    }
    if (action>0) for (int k=0;k<68;k++) {
        float t = sat((action-.47f-rand1(k+700)*.18f)*3.1f), a = k*2.4f;
        float r = t*(50+112*rand1(321+k));
        Point start = orc_at(P(55+orc.lean*54,182),cosf(a)*r,sinf(a)*r*.55f+64*t*(1-t));
        orc_stroke(start,orc_at(start,2,-3),2.5f,1.8f,orc_rgb(1.34f,.94f,.19f),4*t*(1-t));
    }
}
static const char orc_marks[] = " .,:;-+=*%$#&8@/\\|()'`_~^";
static float orc_shape[sizeof orc_marks][6], orc_mean[sizeof orc_marks];
static void orc_font(void) {
    for (int m=0;orc_marks[m];m++) {
        float norm = 0, mean = 0;
        for (int k=0;k<6;k++) {
            float sum=0;
            for (int j=0;j<4;j++) for (int i=0;i<4;i++)
                sum += font[orc_marks[m]-32][k/2*4+j][(k%2)*3+i];
            float v = .172f+.828f*sum/(16*255);
            orc_shape[m][k]=v;
            norm+=v*v;
            mean+=v;
        }
        orc_mean[m]=mean/6;
        for (int k=0;k<6;k++) orc_shape[m][k]/=sqrtf(norm);
    }
}
static void orc_finish(void) {
    for (int j=0;j<GH;j++) for (int i=0;i<GW;i++) {
        float x = orc.ox+(i*2+.5f)*orc.dx, y = orc.oy+(j*3+1)*orc.dy, g = grain[j*GW+i];
        float soil = y-759-15*noise(x*.012f,7)-24*noise(x*.004f,3)-.035f*fabsf(x);
        float rim = expf(-fabsf(soil)*.026f-sq(x*.00119f));
        float cloud = noise(x*.003f,y*.004f)*.8f+noise(x*.008f,y*.013f)*.4f;
        float fog = (.4f+cloud)*expf(-sq(x*.00145f)-sq((y-497)*.00226f));
        V3 sky = orc_rgb(.023f+.068f*fog+.21f*rim,.044f+.193f*fog+.30f*rim,.072f+.186f*fog+.23f*rim);
        if (g>.991f) sky = add3(sky,orc_rgb(.58f,.62f,.39f),fog);
        if (soil>0) sky = orc_tint(orc_rgb(.25f,.19f,.16f),(.08f+g*g)*(.12f+rim));
        float d = sq(x-orc.fruit.x)+sq(y-orc.fruit.y);
        float glow = orc.flare*(.47f*expf(-d*.00014f)+.24f*expf(-d*.000038f));
        sky = add3(sky,orc_rgb(1,.52f,.042f),glow);
        V3 sum = {0};
        float samples[6], energy0 = 0, high = 0;
        for (int k=0;k<6;k++) {
            OrcWash p = orc.layer[(j*3+k/2)*orc.w+i*2+k%2];
            V3 c = add3(p.c,sky,1-p.a);
            float e = .32f*c.x+.56f*c.y+.12f*c.z;
            sum = add3(sum,c,1);
            samples[k]=e;
            energy0 += e;
            high = fmaxf(high,e);
        }
        float lum = energy0/6;
        int mark = (int)(sat(lum*1.25f)*12.1f+2.45f*g);
        if (high>lum+.105f) {
            float best = -1;
            for (int m=1;orc_marks[m];m++) {
                float fit=0;
                for (int k=0;k<6;k++) fit+=samples[k]*orc_shape[m][k];
                fit-=.24f*sq(orc_mean[m]-(.245f+.22f*sat(lum*1.6f)));
                if (fit>best) mark=m,best=fit;
            }
        }
        float power = (.24f+.23f*sat(lum*1.83f))/orc_mean[mark];
        V3 out = orc_tint(sum,(power+.39f*(high-lum)/(lum+.04f))/6);
        lg_buf[j*GW+i] = (Ink){out.x,out.y,out.z,lum,orc_marks[mark]};
    }
}
static void im_orchard(bool first, float u, float v, float action) {
    if (first || orc.w!=GW*2 || orc.h!=GH*3) {
        orc_font();
        free(orc.layer);
        orc.w = GW*2;
        orc.h = GH*3;
        orc.layer = malloc((size_t)orc.w*orc.h*sizeof *orc.layer);
        if (!orc.layer) exit(1);
    }
    memset(orc.layer,0,(size_t)orc.w*orc.h*sizeof *orc.layer);
    float unit = 1000/fminf(PH,PW/1.46f);
    orc.dx = unit*CW/2;
    orc.dy = unit*CH/3;
    orc.ox = .5f*(orc.dx-PW*unit);
    orc.oy = 500+.5f*(orc.dy-PH*unit);
    orc.aa = orc.dy*.62f;
    orc.lean = 2*u-1;
    orc.cut = 306+193*v;
    orc.rise = step3(.07f,.58f,action);
    orc.flare = 1+.62f*sinf(orc.rise*LG_PI)-step3(.65f,.79f,action)+step3(.80f,1,action);
    orc.wind = sinf(19*action)*4*action*(1-action);
    Point rest = P(347+17*orc.lean,orc.cut+orc.lean*98+48);
    orc.fruit = lerp(rest,P(55+orc.lean*54,182),orc.rise);
    orc.fruit.x += 42*sinf(orc.rise*LG_PI);
    if (action>.79f) orc.fruit = rest;
    for (int side=-1;side<=1;side+=2) orc_ribs(side,orc.cut+side*orc.lean*98,false);
    orc_spine();
    orc_tree();
    for (int side=-1;side<=1;side+=2) orc_ribs(side,orc.cut+side*orc.lean*98,true);
    orc_pear(action);
    orc_finish();
}