/* xpprobe: answers questions about the running Windows XP over its first serial port, so
 * dev/vm/xp.sh can read XP's own numbers (window rectangles, system metrics, theme
 * properties) instead of measuring screenshots.
 *
 * It runs hidden, with no window, and reads one command per line from COM1. Each reply ends
 * with a line holding only ".". Commands:
 *
 *   ping                       version, and whether a visual style is active
 *   windows [HWND]             visible top-level windows, front to back; or HWND and its
 *                              visible descendants: HWND Class X,Y WxH [client X,Y WxH] "title"
 *   at X Y                     the window under screen pixel X,Y and its ancestors
 *   metrics                    every GetSystemMetrics value
 *   params                     SystemParametersInfo: non-client metrics, fonts, work area
 *   colors                     GetSysColor, as #rrggbb
 *   theme CLASS [PART [STATE]] every theme property set for the part and state, where it is
 *                              set (state, part, class or global), and the part's sizes.
 *                              CLASS may name an application, as luna.msstyles' sections do:
 *                              TaskBand::Toolbar, StartPanel or Start::Button.
 *   quit                       exit
 *
 * It is freestanding: no C runtime, only kernel32, user32 and uxtheme, so it imports
 * nothing XP lacks. Copyright (C) 2026 winxp-wayland contributors. GPL-3.0-or-later.
 */
#define WIN32_LEAN_AND_MEAN
#define _WIN32_WINNT 0x0501
#define WINVER 0x0501
#include <stdarg.h>
#include <windows.h>
#include <uxtheme.h>
#include <vssym32.h>

#define VERSION 1

void *memset(void *d, int c, size_t n) {
    unsigned char *p = d;
    while (n--) *p++ = (unsigned char)c;
    return d;
}

void *memcpy(void *d, const void *s, size_t n) {
    unsigned char *p = d;
    const unsigned char *q = s;
    while (n--) *p++ = *q++;
    return d;
}

/* --- Output: buffered UTF-8 to the serial port --- */

static HANDLE port;
static char out[4096];
static int outlen;

static void flush(void) {
    DWORD n;
    if (outlen) WriteFile(port, out, outlen, &n, NULL);
    outlen = 0;
}

static void put(const char *s, int n) {
    while (n > 0) {
        int k = (int)sizeof out - outlen;
        if (k > n) k = n;
        memcpy(out + outlen, s, k);
        outlen += k;
        s += k;
        n -= k;
        if (outlen == (int)sizeof out) flush();
    }
}

/* wsprintfW formats at most 1024 characters. */
static WCHAR wbuf[1100];
static char ubuf[3400];

static void say(const WCHAR *fmt, ...) {
    va_list ap;
    int n;
    va_start(ap, fmt);
    wvsprintfW(wbuf, fmt, ap);
    va_end(ap);
    n = WideCharToMultiByte(CP_UTF8, 0, wbuf, -1, ubuf, sizeof ubuf, NULL, NULL);
    if (n > 0) put(ubuf, n - 1);
}

/* --- Parsing --- */

static int parse_int(const WCHAR *s, int *v) {
    int sign = 1, base = 10, n = 0, any = 0;
    if (*s == L'-') { sign = -1; s++; }
    if (s[0] == L'0' && (s[1] == L'x' || s[1] == L'X')) { base = 16; s += 2; }
    for (;; s++, any = 1) {
        int d;
        if (*s >= L'0' && *s <= L'9') d = *s - L'0';
        else if (base == 16 && *s >= L'a' && *s <= L'f') d = *s - L'a' + 10;
        else if (base == 16 && *s >= L'A' && *s <= L'F') d = *s - L'A' + 10;
        else break;
        n = n * base + d;
    }
    *v = sign * n;
    return any && !*s;
}

/* --- Windows --- */

static void window_line(HWND w, int depth) {
    static WCHAR cls[256], title[256];
    RECT r, c;
    POINT o = {0, 0};
    int i;
    GetClassNameW(w, cls, 256);
    InternalGetWindowText(w, title, 256);
    GetWindowRect(w, &r);
    GetClientRect(w, &c);
    ClientToScreen(w, &o);
    for (i = 0; i < depth; i++) say(L"  ");
    say(L"0x%08x %s %d,%d %dx%d", (UINT)(UINT_PTR)w, cls, r.left, r.top, r.right - r.left,
        r.bottom - r.top);
    if (o.x != r.left || o.y != r.top || c.right != r.right - r.left ||
        c.bottom != r.bottom - r.top)
        say(L" client %d,%d %dx%d", o.x, o.y, c.right, c.bottom);
    if (title[0]) say(L" \"%s\"", title);
    say(L"\n");
}

static int tree_depth;

static void tree(HWND w);

static BOOL CALLBACK tree_child(HWND w, LPARAM parent) {
    /* EnumChildWindows walks every descendant: take only direct children here. */
    if (GetParent(w) == (HWND)parent && IsWindowVisible(w)) tree(w);
    return TRUE;
}

static void tree(HWND w) {
    window_line(w, tree_depth);
    tree_depth++;
    EnumChildWindows(w, tree_child, (LPARAM)w);
    tree_depth--;
}

static BOOL CALLBACK top_level(HWND w, LPARAM unused) {
    (void)unused;
    if (IsWindowVisible(w)) window_line(w, 0);
    return TRUE;
}

static void cmd_windows(int argc, WCHAR **argv) {
    int h;
    if (argc < 2) {
        EnumWindows(top_level, 0);
    } else if (parse_int(argv[1], &h) && IsWindow((HWND)(UINT_PTR)h)) {
        tree_depth = 0;
        tree((HWND)(UINT_PTR)h);
    } else {
        say(L"error: no window %s\n", argv[1]);
    }
}

static void cmd_at(int argc, WCHAR **argv) {
    POINT p;
    HWND w;
    int depth = 0;
    if (argc < 3 || !parse_int(argv[1], (int *)&p.x) || !parse_int(argv[2], (int *)&p.y)) {
        say(L"error: usage: at X Y\n");
        return;
    }
    for (w = WindowFromPoint(p); w; w = GetAncestor(w, GA_PARENT)) {
        if (w == GetDesktopWindow()) break;
        window_line(w, depth++);
    }
}

/* --- System metrics, parameters and colors --- */

#define N(x) {x, L## #x}
static const struct { int id; const WCHAR *name; } sm[] = {
    N(SM_CXSCREEN), N(SM_CYSCREEN), N(SM_CXVSCROLL), N(SM_CYHSCROLL), N(SM_CYCAPTION),
    N(SM_CXBORDER), N(SM_CYBORDER), N(SM_CXDLGFRAME), N(SM_CYDLGFRAME), N(SM_CYVTHUMB),
    N(SM_CXHTHUMB), N(SM_CXICON), N(SM_CYICON), N(SM_CXCURSOR), N(SM_CYCURSOR),
    N(SM_CYMENU), N(SM_CXFULLSCREEN), N(SM_CYFULLSCREEN), N(SM_CYKANJIWINDOW),
    N(SM_MOUSEPRESENT), N(SM_CYVSCROLL), N(SM_CXHSCROLL), N(SM_DEBUG), N(SM_SWAPBUTTON),
    N(SM_CXMIN), N(SM_CYMIN), N(SM_CXSIZE), N(SM_CYSIZE), N(SM_CXFRAME), N(SM_CYFRAME),
    N(SM_CXMINTRACK), N(SM_CYMINTRACK), N(SM_CXDOUBLECLK), N(SM_CYDOUBLECLK),
    N(SM_CXICONSPACING), N(SM_CYICONSPACING), N(SM_MENUDROPALIGNMENT), N(SM_PENWINDOWS),
    N(SM_DBCSENABLED), N(SM_CMOUSEBUTTONS), N(SM_SECURE), N(SM_CXEDGE), N(SM_CYEDGE),
    N(SM_CXMINSPACING), N(SM_CYMINSPACING), N(SM_CXSMICON), N(SM_CYSMICON),
    N(SM_CYSMCAPTION), N(SM_CXSMSIZE), N(SM_CYSMSIZE), N(SM_CXMENUSIZE), N(SM_CYMENUSIZE),
    N(SM_ARRANGE), N(SM_CXMINIMIZED), N(SM_CYMINIMIZED), N(SM_CXMAXTRACK),
    N(SM_CYMAXTRACK), N(SM_CXMAXIMIZED), N(SM_CYMAXIMIZED), N(SM_NETWORK),
    N(SM_CLEANBOOT), N(SM_CXDRAG), N(SM_CYDRAG), N(SM_SHOWSOUNDS), N(SM_CXMENUCHECK),
    N(SM_CYMENUCHECK), N(SM_SLOWMACHINE), N(SM_MIDEASTENABLED), N(SM_MOUSEWHEELPRESENT),
    N(SM_XVIRTUALSCREEN), N(SM_YVIRTUALSCREEN), N(SM_CXVIRTUALSCREEN),
    N(SM_CYVIRTUALSCREEN), N(SM_CMONITORS), N(SM_SAMEDISPLAYFORMAT), N(SM_IMMENABLED),
    N(SM_CXFOCUSBORDER), N(SM_CYFOCUSBORDER), N(SM_TABLETPC), N(SM_MEDIACENTER),
    N(SM_STARTER), N(SM_SERVERR2), N(SM_REMOTESESSION),
};

static const struct { int id; const WCHAR *name; } sc[] = {
    N(COLOR_SCROLLBAR), N(COLOR_BACKGROUND), N(COLOR_ACTIVECAPTION),
    N(COLOR_INACTIVECAPTION), N(COLOR_MENU), N(COLOR_WINDOW), N(COLOR_WINDOWFRAME),
    N(COLOR_MENUTEXT), N(COLOR_WINDOWTEXT), N(COLOR_CAPTIONTEXT), N(COLOR_ACTIVEBORDER),
    N(COLOR_INACTIVEBORDER), N(COLOR_APPWORKSPACE), N(COLOR_HIGHLIGHT),
    N(COLOR_HIGHLIGHTTEXT), N(COLOR_BTNFACE), N(COLOR_BTNSHADOW), N(COLOR_GRAYTEXT),
    N(COLOR_BTNTEXT), N(COLOR_INACTIVECAPTIONTEXT), N(COLOR_BTNHIGHLIGHT),
    N(COLOR_3DDKSHADOW), N(COLOR_3DLIGHT), N(COLOR_INFOTEXT), N(COLOR_INFOBK),
    N(COLOR_HOTLIGHT), N(COLOR_GRADIENTACTIVECAPTION), N(COLOR_GRADIENTINACTIVECAPTION),
    N(COLOR_MENUHILIGHT), N(COLOR_MENUBAR),
};

static void cmd_metrics(void) {
    unsigned i;
    for (i = 0; i < sizeof sm / sizeof sm[0]; i++)
        say(L"%s %d\n", sm[i].name, GetSystemMetrics(sm[i].id));
}

static void say_color(COLORREF c) {
    say(L"#%02x%02x%02x", GetRValue(c), GetGValue(c), GetBValue(c));
}

static void cmd_colors(void) {
    unsigned i;
    for (i = 0; i < sizeof sc / sizeof sc[0]; i++) {
        say(L"%s ", sc[i].name);
        say_color(GetSysColor(sc[i].id));
        say(L"\n");
    }
}

static void say_font(const WCHAR *name, const LOGFONTW *f) {
    say(L"%s \"%s\" height=%d weight=%d italic=%d charset=%d quality=%d\n", name,
        f->lfFaceName, f->lfHeight, f->lfWeight, f->lfItalic, f->lfCharSet, f->lfQuality);
}

static void cmd_params(void) {
    NONCLIENTMETRICSW m;
    ICONMETRICSW im;
    RECT wa;
    UINT u;
    BOOL b;
    m.cbSize = sizeof m;
    if (SystemParametersInfoW(SPI_GETNONCLIENTMETRICS, sizeof m, &m, 0)) {
        say(L"iBorderWidth %d\niScrollWidth %d\niScrollHeight %d\n", m.iBorderWidth,
            m.iScrollWidth, m.iScrollHeight);
        say(L"iCaptionWidth %d\niCaptionHeight %d\n", m.iCaptionWidth, m.iCaptionHeight);
        say(L"iSmCaptionWidth %d\niSmCaptionHeight %d\n", m.iSmCaptionWidth,
            m.iSmCaptionHeight);
        say(L"iMenuWidth %d\niMenuHeight %d\n", m.iMenuWidth, m.iMenuHeight);
        say_font(L"lfCaptionFont", &m.lfCaptionFont);
        say_font(L"lfSmCaptionFont", &m.lfSmCaptionFont);
        say_font(L"lfMenuFont", &m.lfMenuFont);
        say_font(L"lfStatusFont", &m.lfStatusFont);
        say_font(L"lfMessageFont", &m.lfMessageFont);
    }
    im.cbSize = sizeof im;
    if (SystemParametersInfoW(SPI_GETICONMETRICS, sizeof im, &im, 0)) {
        say(L"iHorzSpacing %d\niVertSpacing %d\niTitleWrap %d\n", im.iHorzSpacing,
            im.iVertSpacing, im.iTitleWrap);
        say_font(L"lfIconFont", &im.lfFont);
    }
    if (SystemParametersInfoW(SPI_GETWORKAREA, 0, &wa, 0))
        say(L"WorkArea %d,%d %dx%d\n", wa.left, wa.top, wa.right - wa.left, wa.bottom - wa.top);
    if (SystemParametersInfoW(SPI_GETMENUSHOWDELAY, 0, &u, 0)) say(L"MenuShowDelay %u\n", u);
    if (SystemParametersInfoW(SPI_GETFLATMENU, 0, &b, 0)) say(L"FlatMenu %d\n", b);
    if (SystemParametersInfoW(SPI_GETFONTSMOOTHING, 0, &b, 0)) say(L"FontSmoothing %d\n", b);
    if (SystemParametersInfoW(SPI_GETFONTSMOOTHINGTYPE, 0, &u, 0))
        say(L"FontSmoothingType %u\n", u);
    if (SystemParametersInfoW(SPI_GETKEYBOARDCUES, 0, &b, 0)) say(L"KeyboardCues %d\n", b);
    if (SystemParametersInfoW(SPI_GETMENUANIMATION, 0, &b, 0)) say(L"MenuAnimation %d\n", b);
    if (SystemParametersInfoW(SPI_GETMENUFADE, 0, &b, 0)) say(L"MenuFade %d\n", b);
    if (SystemParametersInfoW(SPI_GETDROPSHADOW, 0, &b, 0)) say(L"DropShadow %d\n", b);
    if (SystemParametersInfoW(SPI_GETTOOLTIPANIMATION, 0, &b, 0))
        say(L"ToolTipAnimation %d\n", b);
    if (SystemParametersInfoW(SPI_GETTOOLTIPFADE, 0, &b, 0)) say(L"ToolTipFade %d\n", b);
    say(L"DoubleClickTime %u\nCaretBlinkTime %u\n", GetDoubleClickTime(), GetCaretBlinkTime());
}

/* --- Theme properties --- */

#define P(x) {TMT_##x, L## #x}
static const struct { int id; const WCHAR *name; } props[] = {
    P(FONT),
    P(FROMHUE1), P(FROMHUE2), P(FROMHUE3), P(FROMHUE4), P(FROMHUE5),
    P(TOHUE1), P(TOHUE2), P(TOHUE3), P(TOHUE4), P(TOHUE5),
    P(FROMCOLOR1), P(FROMCOLOR2), P(FROMCOLOR3), P(FROMCOLOR4), P(FROMCOLOR5),
    P(TOCOLOR1), P(TOCOLOR2), P(TOCOLOR3), P(TOCOLOR4), P(TOCOLOR5),
    P(TRANSPARENT), P(AUTOSIZE), P(BORDERONLY), P(COMPOSITED), P(BGFILL),
    P(GLYPHTRANSPARENT), P(GLYPHONLY), P(ALWAYSSHOWSIZINGBAR), P(MIRRORIMAGE),
    P(UNIFORMSIZING), P(INTEGRALSIZING), P(SOURCEGROW), P(SOURCESHRINK),
    P(IMAGECOUNT), P(ALPHALEVEL), P(BORDERSIZE), P(ROUNDCORNERWIDTH), P(ROUNDCORNERHEIGHT),
    P(GRADIENTRATIO1), P(GRADIENTRATIO2), P(GRADIENTRATIO3), P(GRADIENTRATIO4),
    P(GRADIENTRATIO5), P(PROGRESSCHUNKSIZE), P(PROGRESSSPACESIZE), P(SATURATION),
    P(TEXTBORDERSIZE), P(ALPHATHRESHOLD), P(WIDTH), P(HEIGHT), P(GLYPHINDEX),
    P(TRUESIZESTRETCHMARK), P(MINDPI1), P(MINDPI2), P(MINDPI3), P(MINDPI4), P(MINDPI5),
    P(GLYPHFONT),
    P(IMAGEFILE), P(IMAGEFILE1), P(IMAGEFILE2), P(IMAGEFILE3), P(IMAGEFILE4),
    P(IMAGEFILE5), P(GLYPHIMAGEFILE),
    P(TEXT), P(CLASSICVALUE),
    P(OFFSET), P(TEXTSHADOWOFFSET), P(MINSIZE), P(MINSIZE1), P(MINSIZE2), P(MINSIZE3),
    P(MINSIZE4), P(MINSIZE5), P(NORMALSIZE),
    P(SIZINGMARGINS), P(CONTENTMARGINS), P(CAPTIONMARGINS),
    P(BORDERCOLOR), P(FILLCOLOR), P(TEXTCOLOR), P(EDGELIGHTCOLOR), P(EDGEHIGHLIGHTCOLOR),
    P(EDGESHADOWCOLOR), P(EDGEDKSHADOWCOLOR), P(EDGEFILLCOLOR), P(TRANSPARENTCOLOR),
    P(GRADIENTCOLOR1), P(GRADIENTCOLOR2), P(GRADIENTCOLOR3), P(GRADIENTCOLOR4),
    P(GRADIENTCOLOR5), P(SHADOWCOLOR), P(GLOWCOLOR), P(TEXTBORDERCOLOR),
    P(TEXTSHADOWCOLOR), P(GLYPHTEXTCOLOR), P(GLYPHTRANSPARENTCOLOR), P(FILLCOLORHINT),
    P(BORDERCOLORHINT), P(ACCENTCOLORHINT),
    P(BGTYPE), P(BORDERTYPE), P(FILLTYPE), P(SIZINGTYPE), P(HALIGN), P(CONTENTALIGNMENT),
    P(VALIGN), P(OFFSETTYPE), P(ICONEFFECT), P(TEXTSHADOWTYPE), P(IMAGELAYOUT),
    P(GLYPHTYPE), P(IMAGESELECTTYPE), P(GLYPHFONTSIZINGTYPE), P(TRUESIZESCALINGTYPE),
};

static const WCHAR *const origins[] = {L"state", L"part", L"class", L"global"};

static void theme_prop(HTHEME t, int part, int state, int id, const WCHAR *name) {
    PROPERTYORIGIN o;
    int i;
    BOOL b;
    COLORREF c;
    POINT p;
    MARGINS m;
    static LOGFONTW f;
    static WCHAR s[MAX_PATH];

    if (FAILED(GetThemePropertyOrigin(t, part, state, id, &o)) || o > PO_GLOBAL) return;
    say(L"%s ", name);
    if ((id >= 2001 && id <= 2010) || (id >= 3801 && id <= 3899)) {
        if (SUCCEEDED(GetThemeColor(t, part, state, id, &c))) say_color(c);
    } else if (id >= 2201 && id <= 2299) {
        if (SUCCEEDED(GetThemeBool(t, part, state, id, &b))) say(L"%d", b);
    } else if (id == TMT_FONT || id == TMT_GLYPHFONT) {
        if (SUCCEEDED(GetThemeFont(t, NULL, part, state, id, &f)))
            say(L"\"%s\" height=%d weight=%d italic=%d", f.lfFaceName, f.lfHeight, f.lfWeight,
                f.lfItalic);
    } else if (id >= 3001 && id <= 3099) {
        if (SUCCEEDED(GetThemeFilename(t, part, state, id, s, MAX_PATH))) say(L"%s", s);
    } else if (id >= 3201 && id <= 3299) {
        if (SUCCEEDED(GetThemeString(t, part, state, id, s, MAX_PATH))) say(L"\"%s\"", s);
    } else if (id >= 3401 && id <= 3499) {
        if (SUCCEEDED(GetThemePosition(t, part, state, id, &p))) say(L"%d,%d", p.x, p.y);
    } else if (id >= 3601 && id <= 3699) {
        /* MARGINS is left, right, top, bottom, as luna.msstyles writes them. */
        if (SUCCEEDED(GetThemeMargins(t, NULL, part, state, id, NULL, &m)))
            say(L"%d,%d,%d,%d", m.cxLeftWidth, m.cxRightWidth, m.cyTopHeight,
                m.cyBottomHeight);
    } else if (id >= 4001 && id <= 4099) {
        if (SUCCEEDED(GetThemeEnumValue(t, part, state, id, &i))) say(L"%d", i);
    } else if (SUCCEEDED(GetThemeInt(t, part, state, id, &i)) ||
               SUCCEEDED(GetThemeMetric(t, NULL, part, state, id, &i))) {
        say(L"%d", i);
    }
    say(L" (%s)\n", origins[o]);
}

/* Open a class's theme data. For APP::CLASS, theme a hidden window as APP first, as
 * Explorer does its own windows with SetWindowTheme. */
static HTHEME open_theme(WCHAR *name) {
    static HWND w;
    WCHAR *p;
    if (!w) w = CreateWindowExW(0, L"STATIC", L"", 0, 0, 0, 0, 0, HWND_MESSAGE, NULL, NULL, NULL);
    for (p = name; *p; p++) {
        if (p[0] == L':' && p[1] == L':') {
            *p = 0;
            SetWindowTheme(w, name, NULL);
            return OpenThemeData(w, p + 2);
        }
    }
    SetWindowTheme(w, NULL, NULL);
    return OpenThemeData(w, name);
}

static void cmd_theme(int argc, WCHAR **argv) {
    HTHEME t;
    int part = 0, state = 0;
    unsigned i;
    SIZE z;
    if (argc < 2 || (argc > 2 && !parse_int(argv[2], &part)) ||
        (argc > 3 && !parse_int(argv[3], &state))) {
        say(L"error: usage: theme CLASS [PART [STATE]]\n");
        return;
    }
    t = open_theme(argv[1]);
    if (!t) {
        say(L"error: no theme data for %s\n", argv[1]);
        return;
    }
    if (part) {
        say(L"IsThemePartDefined %d\n", IsThemePartDefined(t, part, state));
        if (SUCCEEDED(GetThemePartSize(t, NULL, part, state, NULL, TS_MIN, &z)))
            say(L"PartSize.min %dx%d\n", z.cx, z.cy);
        if (SUCCEEDED(GetThemePartSize(t, NULL, part, state, NULL, TS_TRUE, &z)))
            say(L"PartSize.true %dx%d\n", z.cx, z.cy);
    }
    for (i = 0; i < sizeof props / sizeof props[0]; i++)
        theme_prop(t, part, state, props[i].id, props[i].name);
    CloseThemeData(t);
}

/* --- Main loop --- */

static void run(WCHAR *line) {
    WCHAR *argv[8];
    int argc = 0;
    WCHAR *p = line;
    while (*p && argc < 8) {
        while (*p == L' ') *p++ = 0;
        if (!*p) break;
        argv[argc++] = p;
        while (*p && *p != L' ') p++;
    }
    if (!argc) return;
    if (!lstrcmpW(argv[0], L"ping"))
        say(L"xpprobe %d theme-active=%d\n", VERSION, IsThemeActive());
    else if (!lstrcmpW(argv[0], L"windows")) cmd_windows(argc, argv);
    else if (!lstrcmpW(argv[0], L"at")) cmd_at(argc, argv);
    else if (!lstrcmpW(argv[0], L"metrics")) cmd_metrics();
    else if (!lstrcmpW(argv[0], L"params")) cmd_params();
    else if (!lstrcmpW(argv[0], L"colors")) cmd_colors();
    else if (!lstrcmpW(argv[0], L"theme")) cmd_theme(argc, argv);
    else if (!lstrcmpW(argv[0], L"quit")) {
        say(L"bye\n.\n");
        flush();
        ExitProcess(0);
    } else say(L"error: unknown command %s\n", argv[0]);
}

void entry(void) {
    static char line[1024];
    static WCHAR wline[1024];
    COMMTIMEOUTS to = {MAXDWORD, MAXDWORD, 1000, 0, 0};
    DCB dcb;
    int len = 0;

    /* Opened exclusively: a second copy, started again by autorun, exits here. */
    port = CreateFileW(L"\\\\.\\COM1", GENERIC_READ | GENERIC_WRITE, 0, NULL, OPEN_EXISTING,
                       0, NULL);
    if (port == INVALID_HANDLE_VALUE) ExitProcess(1);
    dcb.DCBlength = sizeof dcb;
    if (GetCommState(port, &dcb)) {
        dcb.BaudRate = CBR_115200;
        dcb.ByteSize = 8;
        dcb.Parity = NOPARITY;
        dcb.StopBits = ONESTOPBIT;
        dcb.fOutxCtsFlow = dcb.fOutxDsrFlow = dcb.fOutX = dcb.fInX = FALSE;
        dcb.fDtrControl = DTR_CONTROL_ENABLE;
        dcb.fRtsControl = RTS_CONTROL_ENABLE;
        SetCommState(port, &dcb);
    }
    SetCommTimeouts(port, &to);
    PurgeComm(port, PURGE_RXCLEAR | PURGE_TXCLEAR);

    for (;;) {
        char c;
        DWORD n;
        if (!ReadFile(port, &c, 1, &n, NULL)) {
            Sleep(200);
            continue;
        }
        if (!n) continue;
        if (c != '\n' && c != '\r') {
            if (len < (int)sizeof line - 1) line[len++] = c;
            continue;
        }
        if (!len) continue;
        line[len] = 0;
        len = 0;
        if (!MultiByteToWideChar(CP_UTF8, 0, line, -1, wline, 1024)) continue;
        run(wline);
        say(L".\n");
        flush();
    }
}
