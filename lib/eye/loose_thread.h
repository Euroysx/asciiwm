typedef struct {
    float *cloth;
    float scale, sx, sy, ox, oy, tension, pull;
    int w, h;
} LutFrame;
static LutFrame lut;

static float lut_ease(float x) {
    x = sat(x);
    return x * x * (3 - 2 * x);
}

static Point lut_bend(float x, float y) {
    float head = lut_ease((465 - y) / 152) * lut_ease((x - 787) / 298);
    float rack = lut_ease((321 - y) / 167);
    float hoof = sat((y - 520) / 200);
    float stretch = lut_ease((552 - x) / 383);
    float h = lut.tension;
    x -= 49 * lut_ease((y-658)/165) * stretch;
    y -= head * 17 + rack * 4;
    y += 16 * lut_ease((530-x)/180) * lut_ease((596-y)/125);
    y += h * (head * (30 + .22f * (x - 1120)) + rack * (.165f * (x - 1040) + 14)
             + hoof * (.27f * (x - 1050) * sat((x - 990) / 200) + 62 * stretch));
    x += h * (rack * .27f * (319 - y) - head * 13) + lut.pull * (31 * hoof * (1 - 2 * stretch) + 23);
    return (Point){x, y};
}

static Point lut_map(Point p) {
    return (Point){(p.x - lut.ox) * lut.sx, (p.y - lut.oy) * lut.sy};
}

static void lut_panel(float value, int count, const float *xy) {
    Point pts[512];
    int n = 0;
    float low = lut.h, high = 0;
    for (int i = 0; i < count; ++i) {
        Point q[4];
        for (int k = 0; k < 4; ++k) {
            int j = (i + count - 1 + k) % count;
            q[k] = lut_map(lut_bend(xy[2*j], xy[2*j + 1]));
        }
        int steps = MIN(10, 2 + (int)(.22f * separation(q[2], q[1])));
        for (int k = 0; k < steps && n < 512; ++k) {
            float a = (float)k / steps, b = 1 - a, t = a*a*(3 - 2*a), d = .43f*a*b;
            float x = mixf(q[1].x, q[2].x, t) + d * (b*(q[2].x - q[0].x) - a*(q[3].x - q[1].x));
            float y = mixf(q[1].y, q[2].y, t) + d * (b*(q[2].y - q[0].y) - a*(q[3].y - q[1].y));
            pts[n++] = (Point){x,y};
            low = fminf(low, y);
            high = fmaxf(high, y);
        }
    }
    for (int j = MAX(0,(int)low); j < lut.h && j+.5f < high; ++j) {
        float xx[512], y = j+.5f;
        int m = 0;
        Point a = pts[n-1];
        for (int i = 0; i < n; ++i) {
            Point b = pts[i];
            if ((a.y > y) != (b.y > y)) {
                float x = mixf(a.x, b.x, (y-a.y)/(b.y-a.y));
                int k = m++;
                while (k && xx[k-1] > x) {
                    xx[k] = xx[k-1];
                    --k;
                }
                xx[k] = x;
            }
            a = b;
        }
        for (int k = 1; k < m; k += 2)
            for (int i = MAX(0,(int)(xx[k-1]+.5f)); i < lut.w && i+.5f < xx[k]; ++i)
                lut.cloth[j * lut.w + i] = value;
    }
}

#define LUT_PANEL(v, ...) lut_panel(v, sizeof((float[]){__VA_ARGS__}) / (2*sizeof(float)), (float[]){__VA_ARGS__})

static void lut_strand(Point a, Point b, float r, float s, float value) {
    float dx = b.x-a.x, dy = b.y-a.y, inv = 1 / (dx*dx + dy*dy + 1e-6f);
    float aa = .45f / lut.sx;
    int i0 = MAX(0, (int)((fminf(a.x-r, b.x-s) - lut.ox - aa)*lut.sx));
    int i1 = MIN(lut.w-1, (int)((fmaxf(a.x+r, b.x+s) - lut.ox + aa)*lut.sx));
    int j0 = MAX(0, (int)((fminf(a.y-r, b.y-s) - lut.oy - aa)*lut.sy));
    int j1 = MIN(lut.h-1, (int)((fmaxf(a.y+r, b.y+s) - lut.oy + aa)*lut.sy));
    for (int j = j0; j <= j1; ++j) {
        float y = lut.oy + (j+.5f)/lut.sy - a.y;
        for (int i = i0; i <= i1; ++i) {
            float x = lut.ox + (i+.5f)/lut.sx - a.x;
            float t = sat((x*dx + y*dy)*inv), w = mixf(r,s,t);
            float d = sq(x-dx*t) + sq(y-dy*t);
            if (d < sq(w+aa)) {
                float *p = &lut.cloth[j*lut.w+i];
                *p = mixf(*p, value, sat(.5f + (w-sqrtf(d))*(.5f/aa)));
            }
        }
    }
}

static void lut_arc(float ink, float w, float middle, float tip, float x0, float y0,
                    float x1, float y1, float x2, float y2, float x3, float y3) {
    Point a = lut_bend(x0, y0);
    float r = w;
    int steps = 5 + (int)((fabsf(x0-x1)+fabsf(x1-x2)+fabsf(x2-x3)+fabsf(y0-y1)+fabsf(y1-y2)+fabsf(y2-y3))*.053f);
    for (int i = 1; i <= steps; ++i) {
        float t = (float)i/steps, b = 1-t, f = b*b*b, g = 3*b*b*t, h = 3*b*t*t, q = t*t*t;
        Point p = lut_bend(f*x0+g*x1+h*x2+q*x3, f*y0+g*y1+h*y2+q*y3);
        float s = b*b*w + 2*t*b*middle + t*t*tip;
        lut_strand(a,p,r,s,ink);
        a = p;
        r = s;
    }
}

static void lut_legs(void) {
    LUT_PANEL(.65f, 547,500, 657,534, 613,599, 577,618, 483,680, 470,702, 461,769, 472,787, 464,806, 447,801, 444,780, 440,705, 433,675, 452,665, 514,590);
    LUT_PANEL(.35f, 528,539, 589,586, 546,613, 457,671, 496,619);
    lut_arc(1.07f,10,10,1, 571,597, 537,635, 479,645, 451,682);
    lut_arc(1.60f,4,8,1, 446,683, 444,719, 449,772, 458,783);
    LUT_PANEL(.91f, 444,780, 458,784, 474,799, 481,821, 457,816, 444,804);
    lut_arc(1.31f,4,4,0, 451,798, 455,807, 466,811, 480,820);
    LUT_PANEL(.68f, 906,538, 992,512, 1036,573, 1136,621, 1160,643, 1151,664, 1084,710, 1041,766, 1008,758, 1027,730, 1061,701, 1117,656, 1107,649, 984,620, 946,612);
    lut_arc(1.42f,9,10,2, 984,603, 1052,609, 1115,626, 1142,648);
    lut_arc(1.47f,5,8,1, 1139,662, 1111,682, 1056,716, 1042,742);
    LUT_PANEL(.99f, 1049,740, 1036,769, 1004,785, 1006,758, 1027,740);
    lut_arc(1.52f,3,4,0, 1017,755, 1010,764, 1008,770, 1006,783);
    lut_arc(.1f,4,3,1, 1021,738, 1033,739, 1040,745, 1047,751);
}

static void lut_body(void) {
    LUT_PANEL(.95f, 441,444, 399,426, 369,396, 329,381, 385,374, 420,386, 468,411);
    lut_arc(1.64f,1,17,2, 339,384, 400,382, 418,431, 458,428);
    lut_arc(.24f,1,11,4, 365,385, 411,390, 410,405, 457,416);
    LUT_PANEL(.92f, 405,470, 452,410, 532,382, 689,399, 776,398, 884,374, 988,333, 1078,285, 1141,366, 1098,416, 1068,487, 1051,534, 1004,576, 930,611, 854,613, 751,588, 663,554, 610,563, 550,595, 470,607, 408,611, 354,625, 335,637, 256,688, 235,710, 211,713, 191,697, 213,679, 241,680, 300,630, 333,593, 352,589, 416,552, 404,508);
    LUT_PANEL(.49f, 399,570, 434,509, 538,444, 614,460, 680,501, 799,543, 866,535, 941,457, 1038,371, 1107,386, 1055,515, 1001,562, 925,598, 854,610, 723,573, 644,546, 562,585, 451,596, 355,610);
    lut_arc(1.82f,5,15,3, 447,414, 557,337, 651,445, 849,384);
    lut_arc(1.58f,1,8,3, 715,403, 849,397, 953,349, 1078,285);
    lut_arc(.58f,3,14,1, 526,404, 651,393, 708,453, 887,386);
    LUT_PANEL(1.12f, 419,444, 491,400, 547,405, 604,445, 549,445, 461,506, 424,549, 411,507);
    lut_arc(1.69f,2,14,1, 409,482, 419,433, 462,401, 520,399);
    lut_arc(1.51f,1,15,0, 424,512, 446,457, 505,409, 555,428);
    lut_arc(.26f,1,26,1, 445,528, 502,463, 527,451, 605,457);
    lut_arc(1.19f,3,34,3, 368,600, 471,567, 539,472, 603,477);
    lut_arc(1.52f,0,8,1, 366,599, 462,565, 489,511, 547,492);
    lut_arc(.14f,2,13,0, 388,604, 529,573, 532,512, 591,506);
    lut_arc(1.26f,2,14,2, 401,605, 484,588, 538,559, 586,530);
    lut_arc(1.48f,1,9,1, 231,694, 326,634, 319,604, 373,593);
    lut_arc(.3f,2,3,1, 242,692, 286,671, 309,641, 343,619);
    LUT_PANEL(1.17f, 224,680, 227,703, 203,722, 172,725, 192,698);
    lut_arc(1.68f,3,5,1, 211,693, 192,708, 193,710, 173,725);
    lut_arc(.05f,5,4,1, 221,681, 225,686, 228,700, 225,712);
    lut_arc(1.18f,2,41,7, 546,415, 628,431, 714,512, 831,488);
    lut_arc(.17f,1,9,1, 560,413, 632,428, 713,475, 844,449);
    lut_arc(.33f,3,26,1, 612,461, 664,503, 779,534, 850,492);
    lut_arc(1.08f,3,22,0, 594,467, 667,540, 730,559, 857,529);
    lut_arc(1.28f,1,12,2, 610,516, 694,535, 721,589, 868,609);
    lut_arc(.16f,1,8,0, 638,534, 705,553, 775,602, 862,592);
    for (int i = 0; i < 9; ++i) {
        float x = 590+29*i, y = 416+18*sinf(i*.38f);
        lut_arc(1.64f,3,8,1,x,y,x+4,y+6,x+9,y+7,x+14,y+8);
    }
    lut_arc(.53f,1,33,4, 781,449, 892,423, 970,345, 1080,310);
    lut_arc(1.36f,1,15,1, 768,436, 879,409, 981,335, 1072,308);
    lut_arc(1.16f,1,34,2, 835,471, 954,413, 1008,331, 1090,330);
    lut_arc(.16f,2,23,2, 901,455, 957,414, 1041,348, 1107,356);
    lut_arc(1.44f,2,14,1, 954,440, 1021,391, 1066,362, 1126,371);
    lut_arc(1.04f,1,25,0, 1012,483, 1049,427, 1063,414, 1125,385);
    for (int i=0; i<6; ++i) {
        float x = 1105-11*i, y = 411+21*i;
        lut_arc(1.46f-i*.093f,0,14,1,x-3,y-26,x-27,y-5,x-18,y+8,x-19,y+24);
    }
    LUT_PANEL(.93f, 855,437, 911,414, 950,434, 978,509, 994,535, 1089,539, 1171,528, 1211,539, 1271,569, 1341,589, 1366,587, 1372,609, 1342,615, 1247,586, 1188,567, 1140,569, 1018,588, 965,593, 906,578, 864,515);
    lut_arc(.10f,2,27,1, 875,431, 782,500, 897,597, 965,593);
    lut_arc(1.37f,1,31,2, 887,422, 795,507, 911,584, 968,579);
    lut_arc(.41f,1,30,1, 907,427, 841,468, 925,577, 999,572);
    lut_arc(1.23f,3,27,0, 914,428, 948,432, 961,569, 1047,550);
    lut_arc(.24f,1,15,2, 939,427, 983,455, 971,551, 1059,543);
    lut_arc(1.48f,1,11,0, 942,445, 962,479, 965,526, 1002,539);
    lut_arc(1.45f,1,15,1, 976,556, 1050,554, 1166,524, 1195,540);
    lut_arc(.31f,3,9,1, 961,575, 1034,580, 1118,546, 1191,553);
    lut_arc(1.47f,2,7,0, 1184,539, 1244,558, 1305,599, 1368,594);
    lut_arc(.38f,1,4,0, 1192,555, 1241,576, 1311,600, 1349,606);
    LUT_PANEL(1.19f, 1353,588, 1379,588, 1406,608, 1420,625, 1381,620, 1353,611);
    lut_arc(1.66f,2,5,0, 1370,594, 1390,599, 1404,615, 1418,623);
    lut_arc(.09f,3,4,1, 1356,586, 1354,596, 1352,604, 1351,614);
}

static void lut_rack(void) {
    lut_arc(.81f,16,20,4, 1146,298, 1148,142, 1032,202, 931,77);
    lut_arc(.87f,13,9,1, 1117,213, 1099,178, 1147,144, 1129,83);
    lut_arc(.96f,12,9,1, 1139,253, 1189,213, 1217,214, 1239,142);
    lut_arc(.92f,9,9,1, 1055,163, 1034,162, 1071,115, 1056,66);
    lut_arc(.9f,8,6,0, 992,139, 981,111, 994,105, 984,67);
    lut_arc(1.29f,2,5,0, 1148,269, 1224,193, 1194,235, 1239,144);
    lut_arc(1.24f,3,4,1, 1148,259, 1122,144, 1030,190, 932,76);
    lut_arc(1.28f,1,4,0, 1119,215, 1115,176, 1147,144, 1129,84);
    lut_arc(1.28f,1,4,0, 1056,167, 1050,129, 1068,119, 1056,66);
    lut_arc(1.09f,21,24,13, 1107,301, 1035,200, 977,256, 810,191);
    lut_arc(1.08f,14,17,0, 814,192, 766,171, 670,172, 601,94);
    lut_arc(1.19f,13,11,0, 739,171, 673,153, 704,102, 662,65);
    lut_arc(1.24f,10,9,0, 702,155, 677,144, 650,140, 638,110);
    lut_arc(1.25f,11,13,1, 824,197, 815,154, 756,137, 774,77);
    lut_arc(1.21f,14,10,0, 939,221, 890,195, 869,151, 894,74);
    lut_arc(1.23f,10,10,1, 894,180, 875,144, 837,151, 826,102);
    lut_arc(1.27f,12,10,0, 1021,239, 966,202, 1015,169, 957,125);
    lut_arc(1.22f,13,11,1, 1069,259, 1077,215, 1021,200, 1040,150);
    lut_arc(.38f,4,10,0, 1099,285, 1053,209, 929,246, 760,173);
    lut_arc(1.71f,3,8,2, 1100,264, 1022,193, 924,235, 764,168);
    lut_arc(1.59f,1,5,1, 779,180, 708,148, 663,164, 603,96);
    lut_arc(1.67f,2,4,1, 735,162, 680,141, 704,94, 662,65);
    lut_arc(1.71f,3,5,0, 827,188, 808,144, 753,139, 774,77);
    lut_arc(1.75f,3,6,0, 934,208, 883,179, 876,141, 894,74);
    lut_arc(1.67f,3,4,0, 1013,221, 986,190, 1007,171, 958,125);
    lut_arc(1.65f,2,5,0, 1074,249, 1074,212, 1025,195, 1041,151);
    lut_arc(1.32f,13,9,1, 1102,277, 1136,249, 1155,233, 1166,166);
    lut_arc(1.7f,3,4,0, 1101,266, 1132,239, 1157,228, 1166,167);
}

static void lut_head(void) {
    LUT_PANEL(.76f, 1096,300, 1076,273, 1024,252, 978,249, 1002,278, 1044,299);
    LUT_PANEL(1.25f, 1065,317, 1011,322, 960,300, 917,265, 973,267, 1030,277, 1075,302);
    lut_arc(.18f,1,30,1, 926,271, 971,280, 1013,318, 1065,306);
    lut_arc(1.56f,1,6,2, 920,266, 980,265, 1039,280, 1066,302);
    lut_arc(.7f,1,7,0, 952,279, 991,285, 1023,297, 1038,307);
    LUT_PANEL(1.01f, 1049,320, 1079,289, 1111,271, 1151,280, 1184,305, 1241,324, 1277,327, 1294,340, 1289,361, 1276,381, 1249,385, 1201,377, 1152,394, 1118,395, 1073,370);
    LUT_PANEL(.44f, 1047,331, 1102,309, 1138,349, 1169,371, 1244,363, 1230,380, 1148,401, 1102,382);
    lut_arc(.12f,1,14,0, 1055,345, 1100,421, 1147,394, 1189,376);
    lut_arc(1.45f,2,18,1, 1073,330, 1105,398, 1150,385, 1188,371);
    lut_arc(.32f,2,10,0, 1098,312, 1141,376, 1166,358, 1228,348);
    lut_arc(1.53f,1,14,0, 1073,296, 1134,249, 1156,306, 1257,326);
    lut_arc(1.42f,2,9,1, 1165,310, 1203,315, 1219,340, 1268,333);
    lut_arc(.22f,1,6,0, 1170,323, 1205,344, 1232,346, 1255,344);
    lut_arc(1.63f,1,13,0, 1193,373, 1227,374, 1265,399, 1289,360);
    lut_arc(.05f,1,7,3, 1213,361, 1234,371, 1251,370, 1281,365);
    LUT_PANEL(.21f, 1257,332, 1279,327, 1296,337, 1291,356, 1275,364, 1265,356);
    lut_arc(1.52f,2,6,1, 1264,331, 1276,326, 1295,328, 1296,345);
    lut_arc(.92f,1,7,1, 1263,345, 1275,358, 1284,344, 1291,346);
    lut_arc(1.68f,1,17,1, 1099,311, 1119,296, 1157,300, 1176,327);
    lut_arc(.015f,4,32,0, 1106,318, 1126,307, 1151,317, 1176,337);
    lut_arc(1.9f,2,8,0, 1116,329, 1132,343, 1142,337, 1158,334);
}

#undef LUT_PANEL

static float lut_front(float y) {
    float front = 128 - 1270 * fminf(lut.pull, 0) - 310 * fmaxf(lut.pull, 0);
    return front + (47*sinf(y*.029f + lut.pull*12) + 31*sinf(y*.085f) + 17*sinf(y*.192f)) * lut_ease((front-84)/312)
         + 87*lut_ease((y-570)/170)*lut_ease((front-91)/262);
}

static void lut_unsew(float action) {
    float shake = lut_ease(action/.4f)*lut_ease((1-action)/.37f);
    for (int j=0; j<lut.h; ++j) {
        float y = lut.oy + (j+.5f)/lut.sy;
        if (y<321 || y>875) continue;
        float f = lut_front(y);
        float keep = lut_ease((y-321)/42);
        for (int i=0; i<lut.w; ++i) {
            float *p = &lut.cloth[j*lut.w+i];
            if (*p <= 0) continue;
            float x = lut.ox+(i+.5f)/lut.sx;
            if (x>1075) break;
            float r = rand1((i/3)*131u+(j/4)*19373u);
            float fray = lut_ease((f-x+76*r)/80);
            float fly = shake * lut_ease((1004-x+61*r)/219) * (.4f+.57f*r);
            *p *= (1-keep*fray)*(1-keep*fly);
        }
    }
}

static void lut_floss(void) {
    float v = lut.tension + .4f, cut = lut_front(510);
    float f = lut_ease((cut-80)/270);
    for (int k=0; k<23; ++k) {
        float a = rand1(2001+5*k), b = rand1(499+28*k), c = rand1(1331+11*k);
        float y = k<6 ? 599+23*k : 400+(k-6)*12;
        float front = lut_front(y);
        float open = k<6 ? sat((front-168-21*k)/78) : sat((front-370-38*a)/110);
        if (open <= 0) continue;
        float root = front + 9 + 34*b;
        if (k<6) {
            float gather = lut_ease((front-365)/360);
            y = mixf(y,515+70*b, gather);
            root = mixf(root, lut_front(y)+24, gather);
            open *= 1-lut_ease((front-396)/212)*.55f;
        }
        float len = (root - 61 - 93*c)*(.27f+.71f*a)*open;
        float amp = (33+92*b)*(.40f+.85f*v)*open;
        float w = (1.8f+3.8f*c)*open;
        float light = (.66f + 1.13f*rand1(k*89+33))*open;
        Point prev = {root,y};
        for (int i=1; i<=48; ++i) {
            float t = i/48.f;
            float q = (3.3f+5.2f*c)*t + 23*b + 5*lut.pull;
            float s = sinf(t*LG_PI);
            float twist = (a>.6f ? .96f : .23f)*amp*s;
            Point next = {root-t*len+twist*sinf(q), y + amp*s*cosf(q) + t*open*((v-.46f)*318 + 132*(a-.55f))};
            next.x = fmaxf(53,next.x);
            next.y = fminf(825,next.y);
            float radius = w*(1-.64f*t);
            lut_strand(prev,next,radius,radius, light*(.76f+.24f*cosf(t*28)));
            prev = next;
        }
    }
    float root = fmaxf(cut,186), y = mixf(712,513,f);
    float end = 585+(v-.4f)*411;
    float slack = 1+.48f*lut.tension;
    float glow = 1.53f + .26f*f;
    Point prev = lut_bend(182,718);
    prev.x = mixf(prev.x,root+37,f);
    prev.y = mixf(prev.y,y,f);
    for (int i=1; i<=110; ++i) {
        float t = i/110.f, s = 1-t;
        float q = (10+4*f)*t-lut.pull*3;
        Point next = {mixf(root,76,t) + slack*(83+85*f)*s*t*4*sinf(q+LG_PI),
                      mixf(y,end,t) + slack*(72+56*f)*s*t*4*cosf(q+LG_PI)};
        next.y = fminf(843,next.y);
        lut_strand(prev,next,3.9f,3.9f,glow*(.84f+.16f*cosf(t*38)));
        prev = next;
    }
}

static void lut_flock(float a) {
    if (a <= 0) return;
    static const float flight[][3] = {
        {87,170,.69f}, {203,237,1.03f}, {278,118,.81f}, {368,189,.58f},
        {448,270,1.15f}, {554,155,.78f}, {614,248,.49f}, {143,333,.52f}, {319,314,.66f}
    };
    for (int k=0; k<9; ++k) {
        float b = rand1(k+84), t = lut_ease((a-.15f*b)/.35f)*lut_ease((1-a-.1f*b)/.31f);
        if (t<=0) continue;
        float size = flight[k][2], flap = sinf(a*24 + 3*k);
        float x = mixf(fmaxf(280+510*b,lut_front(490)+24),flight[k][0]+(a-.5f)*154,t);
        float y = mixf(417+119*rand1(k+62),flight[k][1]+13*flap,t)-60*sinf(t*LG_PI);
        float s = size*t, glow = (1.8f+.45f*b)*lut_ease(t*4);
        Point center = P(x,y);
        for (int d=-1; d<=1; d+=2) {
            Point elbow = P(x+27*s*d,y-(24+14*flap+5*d)*s);
            Point tip = P(x+62*s*d,y-(33+32*flap+13*d)*s);
            lut_strand(center,elbow,6*s,9*s,glow);
            lut_strand(elbow,tip,9*s,.6f*s,glow);
        }
        lut_strand(P(x-4*s,y+10*s),P(x+8*s,y-9*s),1.5f*s,6*s,glow*1.3f);
    }
}

static Ink lut_silk(float z, float r) {
    float s = sat(z), g = sat((z-.91f)*1.38f);
    const char *ramp = ".:-=+*%#&@#@";
    int k = MIN(11, (int)(s*9.2f+2.7f*r));
    return (Ink){sat(z*1.49f), .042f*s + .18f*sq(s) + .63f*sq(g), .090f*s+.44f*sq(g), s, ramp[k]};
}

static void lut_show(void) {
    for (int j=0; j<GH; ++j) {
        float y = lut.oy + (j+.5f)*4/lut.sy;
        for (int i=0; i<GW; ++i) {
            float x = lut.ox + (i+.5f)*3/lut.sx;
            int k = j*GW+i;
            float r = grain[k], z = 0, high = 0;
            for (int b=0; b<4; ++b) {
                float *p = lut.cloth + lut.w*(4*j+b) + i*3;
                for (int a=0; a<3; ++a) {
                    z += p[a];
                    high = fmaxf(high,p[a]);
                }
            }
            float l = (.034f + .052f*r + .024f * ((i+j)&1)) * (1.3f - .52f*sat(sq((x-800)/845)+sq((y-450)/548)));
            l += .023f*rand1(i+27) + .026f*rand1(j+720);
            Ink c = {l*.95f,l*.82f,l,.2f, ((i+j)&1) ? ':' : '='};
            if (high > .01f) {
                float t = .5f+.5f*sinf(.29f*x + .14f*y + 3*sinf(x*.022f+y*.041f));
                float q = (1.00f+.16f*r-.19f*t*t)*(z/12);
                float m = q + .34f*sat(q*5)*(high-q);
                Ink silk = lut_silk(m,r);
                if (m > .54f && r > .7f) silk.ch = t>.64f ? '%' : 'X';
                if (z < high * 5.4f) {
                    float *p = lut.cloth + lut.w*(4*j) + i*3;
                    float dx = p[2]+p[2+3*lut.w] - p[0]-p[3*lut.w];
                    float dy = p[3*lut.w]+p[2+3*lut.w] - p[0]-p[2];
                    silk.ch = fabsf(dx) < .45f*fabsf(dy) ? (dy>0?'=':'-') : fabsf(dy)<.42f*fabsf(dx) ? '|' : dx*dy>0 ? '/' : '\\';
                }
                c = lg_mix(c, silk, sat(m*5));
            }
            lg_buf[k] = c;
        }
    }
    Point eye = lut_map(lut_bend(1136,318));
    int i = (int)(eye.x/3), j = (int)(eye.y/4);
    for (int q=-2; q<=2; ++q) lg_put(i+q,j,(Ink){.095f,.018f,.019f,.25f,':'});
    lg_put(i-1,j,(Ink){1,.63f,.23f,.8f,'@'});
    lg_put(i,j,(Ink){1,.93f,.68f,1,'@'});
}

static void im_loose_thread(bool first, float u, float v, float action) {
    lut.w = 3*GW;
    lut.h = 4*GH;
    if (first) {
        free(lut.cloth);
        lut.cloth = malloc((size_t)lut.w*lut.h*sizeof(float));
        if (!lut.cloth) exit(1);
    }
    memset(lut.cloth,0,(size_t)lut.w*lut.h*sizeof(float));
    lut.scale = fminf(PW/1600.f, PH/900.f);
    lut.ox = 800 - .5f*PW/lut.scale;
    lut.oy = 450 - .5f*PH/lut.scale;
    lut.sx = lut.scale*3/CW;
    lut.sy = lut.scale*4/CH;
    lut.tension = v-.4f;
    lut.pull = u-.6f;
    lut_legs();
    lut_body();
    lut_rack();
    lut_head();
    lut_unsew(action);
    lut_floss();
    lut_flock(action);
    lut_show();
}
