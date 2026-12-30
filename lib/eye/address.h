static float addr_phase(float x, float y) {
    float a = .947f*x + .32f*y, b = .947f*y - .32f*x;
    a += .095f + .017f*sinf(7*b + 2*a) + .005f*sinf(14*b - 8*a);
    b += .14f + .022f*sinf(6*a - 2*b) + .005f*sinf(14*a + 8*b);
    float d = b < 0 ? sqrtf(a*a + b*b) : fabsf(sqrtf(sq(a+1.25f) + b*b) - 1.25f);
    d = smax(d, .94f*b-.40f+.13f*sinf(5*a), .123f);
    float f = d*13.6f + .22f*noise(6*x, 7*y);
    f += (atan2f(b+.28f, a+.17f) - atan2f(b+.37f, a-.17f) +
          atan2f(b-.36f, a-.27f) - atan2f(b-.16f, a-.54f) +
          atan2f(b-.23f, a+.32f) - atan2f(b-.31f, a+.37f))/tau;
    return f;
}

static Ink addr_print(float x, float y, float g) {
    float a = .947f*x + .32f*y, b = .947f*y - .32f*x;
    float r = sqrtf(sq(a/(.722f+.055f*b)) + sq(b/.977f));
    float n = noise(4*x, 4*y), fog = sat(1.24f-r), fleck = g > .99f ? .4f*rand1((int)(g*50000)) : 0;
    float haze = 1/(1+sq(x+.47f)+sq(y+.3f));
    float bg = (.50f + .47f*n + .21f*g)*(.49f + 1.45f*haze);
    Ink p = {.141f*bg + .19f*fog + fleck, .14f*bg + .055f*fog + .64f*fleck, .18f*bg + .023f*fog + .36f*fleck, .05f, g < .57f ? ' ' : g < .9f ? '.' : ':'};
    if (r > 1.19f)
        return p;
    float wear = noise(15*x, 16*y);
    float press = step3(1.045f,.81f,r+.14f*(n-.5f)+.1f*(wear-.5f)+.08f*(g-.5f));
    float k = addr_phase(x,y), d = fabsf(k - floorf(k+.5f));
    float ridge = step3(.36f,.09f,d+.046f*(.5f-g)+.11f*(.5f-wear));
    float scar = fabsf(b - .31f + .25f*a + .024f*sinf(14*a));
    float rub = 1-.70f*step3(.024f,.0f,scar)*step3(.45f,.0f,fabsf(a+.31f));
    float flash = 1/(1+sq((x+.34f)*3.5f)+sq((y+.21f)*2.4f));
    float light = rub*(.40f+.60f*n+.46f*wear+.30f*g)*(.60f+.46f*fog-.22f*y+.58f*flash);
    float l = press*light*(.18f+1.29f*ridge);
    p.r += l;
    p.g += l*(.31f+.24f*ridge+.10f*flash+.08f*wear);
    p.b += l*(.02f+.073f*ridge+.086f*flash+.047f*wear);
    if (l>.12f)
        p.ch = ".:;~+*%%#&@"[(int)(sat(.59f*l+.32f*g)*10.99f)];
    return p;
}

typedef struct {
    float x, y, r, ox, oy;
} AddrLens;

static float addr_mod(float x, float n) { return x - n*floorf(x/n+.5f); }

static float addr_road(float x, float y) {
    return addr_mod(addr_phase(.084f*x, .084f*y), 1)*.88f;
}

static Ink addr_paving(float x, float y, float g) {
    float t = .8f*x + .6f*y, z = .8f*y - .6f*x;
    float a = addr_mod(t,1.44f), b = addr_mod(z,1.8f);
    float f = addr_road(x,y), h = fabsf(f);
    bool side = fabsf(a) < fabsf(b);
    float d = fabsf(side ? a : b), q = side ? z : t;
    float m = fminf(h-.144f,d-.088f);
    float light = .15f+g*.08f+.11f*noise(x*5,y*5);
    float pole = fabsf(addr_mod(q,.36f));
    float lamp = step3(.099f,.018f,fabsf(m)+pole*.67f);
    Ink p = {light*.56f,light*.78f,light,.2f,g>.42f ? ':' : '.'};
    if (m < 0) {
        float l = .38f + .08f*g + .18f*noise(x*3,y*3);
        p = (Ink){l*.57f,l*.67f,l*.82f,.4f,g>.6f ? '+' : '-'};
        if (h < .024f && d>.10f && fabsf(addr_mod(t+.41f*z,.16f))<.055f)
            p = (Ink){1.32f,.93f,.39f,.8f,side ? '/' : '\\'};
        if ((d>.115f && d<.195f && h<.113f) || (h>.156f && h<.23f && d<.08f))
            p = (Ink){1.4f,1.32f,1.10f,.85f,side ? '\\' : '/'};
    }
    float curb = step3(.047f,.002f,fabsf(m));
    if (curb>.42f)
        p.ch = curb>.78f ? '%' : '+';
    if (lamp>.58f)
        p.ch = '@';
    p.r += 1.20f*curb + 1.87f*lamp;
    p.g += .69f*curb + 1.22f*lamp;
    p.b += .20f*curb + .36f*lamp;
    return p;
}

static void addr_block(AddrLens l, int a, int b) {
    if (!(a%4) || !(b%5))
        return;
    float x = (.8f*a-.6f*b)*.36f, y = (.6f*a+.8f*b)*.36f;
    float X = x-l.ox, Y = (y-l.oy)*.74f;
    if (fabsf(X)>1.25f || Y< -1.24f || Y>1.80f)
        return;
    float gap = fabsf(addr_road(x,y))-.139f;
    if (gap<.095f)
        return;
    uint32_t seed = (uint32_t)a*17239u + (uint32_t)b*561367u;
    float w = fminf(.141f, gap), height = .19f + .33f*sq(rand1(seed+1));
    float col = .61f+.72f*rand1(seed+2);
    int i0 = MAX(0,lg_i(l.x + (X-1.4f*w)*l.r));
    int i1 = MIN(GW-1,lg_i(l.x + (X+1.4f*w)*l.r));
    int j0 = MAX(0,lg_j(l.y + (Y-height-1.04f*w)*l.r));
    int j1 = MIN(GH-1,lg_j(l.y + (Y+1.04f*w)*l.r));
    for (int i=i0; i<=i1; i++) {
        float u = (lg_x(i)-l.x)/l.r-X;
        if (fabsf(u)>1.4f*w)
            continue;
        bool left = u < .2f*w;
        float front = .74f*fminf((w+.6f*u)/.8f, (w-.8f*u)/.6f);
        float back = .74f*fmaxf((-w+.6f*u)/.8f, (-w-.8f*u)/.6f);
        float e = fminf(fabsf(u-.2f*w),1.4f*w-fabsf(u));
        for (int j=j0; j<=j1; j++) {
            float v = (lg_y(j)-l.y)/l.r-Y;
            if (v>front || v<back-height)
                continue;
            float z = front-v;
            Ink p;
            if (z>height) {
                float d = fminf(z-height,v+height-back);
                p = (Ink){.31f*col,.48f*col,.62f*col,.5f, d>.055f ? '#' : '='};
                if (d<.034f)
                    p = (Ink){.71f*col,.90f*col,1.1f*col,.65f,left ? '\\' : '/'};
            } else {
                float shade = col*(left ? .47f : .31f)*(.91f+.42f*z/height);
                p = (Ink){.69f*shade,.81f*shade,shade,.4f,'|'};
                int pane = (int)floorf((u+1.4f*w)*17);
                float r = rand1(seed+pane*3391u+1103u*(int)(z*10));
                if (e<.011f)
                    p = (Ink){.36f,.45f,.5f,.55f,'|'};
                else if (r>.33f && fabsf(addr_mod(z-.05f,.10f))<.039f && fabsf(addr_mod(u+1.4f*w-.03f,.06f))<.025f)
                    p = (Ink){1.44f+r*1.14f,.43f+r*1.47f,.04f+r*.68f,.85f,'#'};
                else
                    p.ch = ':';
            }
            lg_buf[j*GW+i] = p;
        }
    }
}

static void addr_city(AddrLens l) {
    int i0 = MAX(0,lg_i(l.x-l.r)), i1 = MIN(GW-1,lg_i(l.x+l.r));
    int j0 = MAX(0,lg_j(l.y-l.r)), j1 = MIN(GH-1,lg_j(l.y+l.r));
    for (int j=j0; j<=j1; j++)
        for (int i=i0; i<=i1; i++) {
            int k = j*GW+i;
            float x = (lg_x(i)-l.x)/l.r, y = (lg_y(j)-l.y)/l.r;
            field[4][k] = 0;
            lg_buf[k] = addr_paving(l.ox+x,l.oy+y/.74f,grain[k]);
        }
    int a = (int)((.8f*l.ox+.6f*l.oy)/.36f), b = (int)((.8f*l.oy-.6f*l.ox)/.36f);
    for (int s=-14; s<=16; s++)
        for (int t=-7; t<=8; t++)
            addr_block(l,a+t,b+s-t);
    float dx = 2.f*CW/(PH*l.r), dy = 2.f*CH/(PH*l.r);
    int rx = (int)(.154f/dx), ry = (int)(.154f/dy);
    for (int j=j0; j<=j1; j++)
        for (int i=i0; i<=i1; i++) {
            Ink p = lg_buf[j*GW+i];
            if (p.r<1.67f || !(p.ch=='#' || p.ch=='@'))
                continue;
            float watts = (p.ch=='@' ? .83f : .55f)*fminf(1,dx*dy*450);
            for (int b=MAX(j0,j-ry); b<=MIN(j1,j+ry); b++)
                for (int a=MAX(i0,i-rx); a<=MIN(i1,i+rx); a++) {
                    float t = sat(1-42*(sq((a-i)*dx)+sq((b-j)*dy)));
                    field[4][b*GW+a] += watts*sq(t);
                }
        }
}

static Ink addr_brass(float sun, float l) {
    float h = .72f + .45f*sq(sun) + 1.22f*step3(.91f,1,sun) + .91f*step3(.16f,.02f,fabsf(sun+.84f));
    float p = h*l;
    return (Ink){p,p*(.60f+.17f*h),p*(.18f+.23f*h),.7f,p>1.49f ? '@' : p>.84f ? '#' : p>.46f ? '%' : ':'};
}

static Ink addr_frame(float x, float y, float d, Ink p) {
    float a = .72f*x+.694f*y, b = .72f*y-.694f*x;
    if (a>1.074f && fabsf(b)<.22f) {
        float width = a<1.21f ? .113f : a<1.4f ? .17f : .179f;
        float t = b/width;
        if (fabsf(t)<1) {
            float s = .53f+.4f*sq(t)+1.36f*step3(.58f,0,fabsf(t-.32f));
            if (a<1.49f || (a>1.59f && a<1.69f)) {
                float ring = fabsf(addr_mod(a,.093f));
                return addr_brass(t, s*(ring<.022f ? .45f : 1.0f));
            }
            float wood = (.25f+.61f*step3(.7f,0,fabsf(t-.36f))+.23f*sq(t))*(.84f+.20f*sinf(a*72));
            return (Ink){wood,.61f*wood,.41f*wood,.52f,wood>.62f ? '%' : (sinf(a*72)<0 ? ':' : '\\')};
        }
    }
    if (d>1.138f) {
        float shadow = step3(1.17f,1.46f,d+.055f*b-.05f*a);
        if (a>1)
            shadow *= step3(.15f,.31f,fabsf(b+.036f));
        return lg_lit(p,.057f+.943f*shadow);
    }
    if (d>=1) {
        float sun = (-.49f*x-.87f*y)/d;
        float l = .24f+1.47f*step3(.043f,.016f,fabsf(d-1.037f))+1.23f*step3(.046f,.008f,fabsf(d-1.107f));
        return addr_brass(sun,l);
    }
    float glint = step3(.12f,0,fabsf(d-.916f))*step3(.57f,.98f,-a)+.41f*step3(.29f,0,fabsf(b-.54f))*step3(.04f,.8f,-a);
    p = lg_lit(p,1-.68f*step3(.79f,1,d));
    if (glint>.61f)
        p.ch = glint>1 ? '@' : '%';
    p.r += .76f*glint;
    p.g += .93f*glint;
    p.b += 1.18f*glint;
    return p;
}

static Ink addr_outage(Ink p, float d, float x, float y, float action, float px, float py) {
    float r = sqrtf(x*x+y*y);
    float dark = step3(.005f,.14f,action*(1+.95f*sat(r*.7f)));
    float dist = r < 1 ? .30f*r : .30f + .49f*(1-1/r);
    float power = step3(.29f,.42f,action-.71f*dist);
    float wave = step3(.09f,.0f,fabsf(action-.71f*dist-.38f));
    float low = d<1 ? .063f : d<1.14f ? .115f : .12f;
    p = lg_lit(p,1-dark*(1-power)*(1-low)+.75f*wave);
    if (d<1) {
        float flare = dark*(1-step3(.36f,.64f,action));
        float halo = flare*(1.18f/(1+sq(r*8))+1.49f/(1+sq(r*21)));
        p.r += halo;
        p.g += .48f*halo;
        p.b += .08f*halo;
        if (fabsf(x)<px && fabsf(y)<py)
            p = lg_mix(p,(Ink){2.73f,2.19f,1.38f,1,'#'},flare);
    }
    return p;
}

static void im_address(bool first, float u, float v, float action) {
    float scale = fminf(1, PW/(1.49f*PH));
    float cx = .78f*tanhf((u-.43f)*4.28f)+.044f, cy = .378f*(2*v-1);
    AddrLens l = {(cx-.14f)*scale,cy*scale,.484f*scale,cx*9.5f,cy*10};
    if (first)
        for (int j=0; j<GH; j++)
            for (int i=0; i<GW; i++) {
                int k = j*GW+i;
                Ink p = addr_print(lg_x(i)/scale+.14f,lg_y(j)/scale,grain[k]);
                field[0][k] = p.r;
                field[1][k] = p.g;
                field[2][k] = p.b;
                field[3][k] = p.ch;
            }
    addr_city(l);
    float sx = 0, sy = 0, nearest = .75f;
    if (action>0) {
        for (int j=MAX(0,lg_j(l.y-l.r)); j<=MIN(GH-1,lg_j(l.y+l.r)); j++)
            for (int i=MAX(0,lg_i(l.x-l.r)); i<=MIN(GW-1,lg_i(l.x+l.r)); i++) {
                Ink p = lg_buf[j*GW+i];
                if (p.ch!='#' || p.r<1.6f)
                    continue;
                float x = (lg_x(i)-l.x)/l.r, y = (lg_y(j)-l.y)/l.r;
                float q = x*x+y*y;
                if (q<nearest)
                    sx=x, sy=y, nearest=q;
            }
    }
    for (int j=0; j<GH; j++)
        for (int i=0; i<GW; i++) {
            int k = j*GW+i;
            float x = (lg_x(i)-l.x)/l.r, y = (lg_y(j)-l.y)/l.r;
            float d = sqrtf(x*x+y*y);
            Ink p = d<1 ? lg_buf[k] : (Ink){field[0][k],field[1][k],field[2][k],.3f,(char)field[3][k]};
            if (d<1) {
                float glow = field[4][k]/(1+field[4][k]);
                p.r += .85f*glow;
                p.g += .37f*glow;
                p.b += .07f*glow;
            }
            p = addr_frame(x,y,d,p);
            if (action>0)
                p = addr_outage(p,d,x-sx,y-sy,action,fmaxf(.061f,2.1f*CW/(PH*l.r)),fmaxf(.057f,1.5f*CH/(PH*l.r)));
            lg_buf[k] = p;
        }
}
