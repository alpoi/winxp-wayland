/* xpprobe: answers questions about the running Windows XP over its first serial port, so
 * dev/vm/xp.sh can read XP's own numbers (window rectangles, system metrics, theme
 * properties) instead of measuring screenshots.
 *
 * It runs hidden, with no window, and reads one command per line from COM1. Each reply ends
 * with a line holding only ".". dev/vm/README.md lists the commands; dev/vm/xp.sh itself also
 * sends "ping" (is it running?) and "quit" (before loading a newer one).
 *
 * It is freestanding: no C runtime, only kernel32, user32, gdi32, uxtheme, comctl32, shell32 and
 * advapi32, so it imports nothing XP lacks. Its manifest (probe.rc) asks for comctl32 6, the
 * themed controls.
 * Copyright (C) 2026 winxp-wayland contributors. GPL-3.0-or-later.
 */
#define WIN32_LEAN_AND_MEAN
#define _WIN32_WINNT 0x0501
#define WINVER 0x0501
#include <stdarg.h>
#include <windows.h>
#include <commctrl.h>
#include <shlobj.h>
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

/* What the user could tell of a control besides its place: an edit's text and selection
 * (InternalGetWindowText doesn't know it), a combo box's choice, a hot key (its modifiers, Shift
 * 1, Ctrl 2, Alt 4 and extended 8, then its virtual key), and whether it's ticked, disabled, the
 * default button or has the focus. */
static void control_state(HWND w, const WCHAR *cls) {
    static WCHAR text[1024];
    GUITHREADINFO gui;
    DWORD_PTR r;
    if (!lstrcmpiW(cls, L"Edit")) {
        text[0] = 0;
        SendMessageTimeoutW(w, WM_GETTEXT, 1024, (LPARAM)text, SMTO_ABORTIFHUNG, 500, &r);
        say(L" text \"%s\"", text);
        if (SendMessageTimeoutW(w, EM_GETSEL, 0, 0, SMTO_ABORTIFHUNG, 500, &r))
            say(L" selected %d-%d", LOWORD(r), HIWORD(r));
    }
    if (!lstrcmpiW(cls, L"ComboBox") &&
        SendMessageTimeoutW(w, CB_GETCURSEL, 0, 0, SMTO_ABORTIFHUNG, 500, &r))
        say(L" choice %d", (int)r);
    if (!lstrcmpiW(cls, HOTKEY_CLASSW) &&
        SendMessageTimeoutW(w, HKM_GETHOTKEY, 0, 0, SMTO_ABORTIFHUNG, 500, &r))
        say(L" hotkey %d:0x%02x", HIBYTE(r), LOBYTE(r));
    if (!lstrcmpiW(cls, L"Button") &&
        SendMessageTimeoutW(w, BM_GETCHECK, 0, 0, SMTO_ABORTIFHUNG, 500, &r) && r == BST_CHECKED)
        say(L" ticked");
    if (!IsWindowEnabled(w)) say(L" disabled");
    if (!lstrcmpiW(cls, L"Button") &&
        (GetWindowLongW(w, GWL_STYLE) & BS_TYPEMASK) == BS_DEFPUSHBUTTON)
        say(L" default");
    gui.cbSize = sizeof gui;
    if (GetGUIThreadInfo(GetWindowThreadProcessId(w, 0), &gui) && gui.hwndFocus == w)
        say(L" focus");
}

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
    if (depth > 0) {
        /* A control's font, as WM_GETFONT gives it: GDI's handles work across processes. */
        DWORD_PTR font = 0;
        LOGFONTW f;
        if (SendMessageTimeoutW(w, WM_GETFONT, 0, 0, SMTO_ABORTIFHUNG, 500, &font) && font &&
            GetObjectW((HFONT)font, sizeof f, &f))
            say(L" font \"%s\" %d %d", f.lfFaceName, f.lfHeight, f.lfWeight);
    }
    if (depth > 0) control_state(w, cls);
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

/* What a hot key control calls each key: by its virtual key, and as an extended one. */
static void cmd_keys(int argc, WCHAR **argv) {
    WCHAR plain[64], extended[64];
    UINT vk, scan;
    (void)argc;
    (void)argv;
    for (vk = 1; vk < 255; vk++) {
        scan = MapVirtualKeyW(vk, 0);
        if (!scan) continue;
        plain[0] = extended[0] = 0;
        GetKeyNameTextW((LONG)(scan << 16), plain, 64);
        GetKeyNameTextW((LONG)(scan << 16 | 1 << 24), extended, 64);
        say(L"0x%02x \"%s\" \"%s\"\n", vk, plain, extended);
    }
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

/* A locale (the user's, or an LCID): its formats, and the time and date as the tray clock formats them. */
static const struct { LCTYPE id; const WCHAR *name; } lc[] = {
    {LOCALE_ILANGUAGE, L"ILANGUAGE"}, {LOCALE_SENGLANGUAGE, L"SENGLANGUAGE"},
    {LOCALE_SENGCOUNTRY, L"SENGCOUNTRY"}, {LOCALE_STIMEFORMAT, L"STIMEFORMAT"},
    {LOCALE_ITIME, L"ITIME"}, {LOCALE_ITLZERO, L"ITLZERO"}, {LOCALE_S1159, L"S1159"},
    {LOCALE_S2359, L"S2359"}, {LOCALE_SSHORTDATE, L"SSHORTDATE"}, {LOCALE_SLONGDATE, L"SLONGDATE"},
};

static void cmd_locale(int argc, WCHAR **argv) {
    static WCHAR v[256];
    unsigned i;
    int id;
    LCID l = LOCALE_USER_DEFAULT;
    SYSTEMTIME t;
    if (argc >= 2) {
        if (!parse_int(argv[1], &id)) {
            say(L"error: usage: locale [LCID]\n");
            return;
        }
        l = (LCID)id;
    }
    for (i = 0; i < sizeof lc / sizeof lc[0]; i++) {
        if (!GetLocaleInfoW(l, lc[i].id, v, 256)) v[0] = 0;
        say(L"%s \"%s\"\n", lc[i].name, v);
    }
    GetLocalTime(&t);
    GetTimeFormatW(l, TIME_NOSECONDS, &t, NULL, v, 256);
    say(L"time \"%s\"\n", v);
    GetDateFormatW(l, DATE_LONGDATE, &t, NULL, v, 256);
    say(L"longdate \"%s\"\n", v);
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
    if (SystemParametersInfoW(SPI_GETFONTSMOOTHINGCONTRAST, 0, &u, 0))
        say(L"FontSmoothingContrast %u\n", u);
    if (SystemParametersInfoW(SPI_GETKEYBOARDCUES, 0, &b, 0)) say(L"KeyboardCues %d\n", b);
    if (SystemParametersInfoW(SPI_GETMENUANIMATION, 0, &b, 0)) say(L"MenuAnimation %d\n", b);
    if (SystemParametersInfoW(SPI_GETMENUFADE, 0, &b, 0)) say(L"MenuFade %d\n", b);
    if (SystemParametersInfoW(SPI_GETDROPSHADOW, 0, &b, 0)) say(L"DropShadow %d\n", b);
    if (SystemParametersInfoW(SPI_GETTOOLTIPANIMATION, 0, &b, 0))
        say(L"ToolTipAnimation %d\n", b);
    if (SystemParametersInfoW(SPI_GETTOOLTIPFADE, 0, &b, 0)) say(L"ToolTipFade %d\n", b);
    say(L"DoubleClickTime %u\nCaretBlinkTime %u\n", GetDoubleClickTime(), GetCaretBlinkTime());
}

/* Effects' method to smooth screen fonts, until logoff, and everything drawn again with it. */
static void cmd_smoothing(int argc, WCHAR **argv) {
    const WCHAR *how = argc > 1 ? argv[1] : L"";
    BOOL none = !lstrcmpW(how, L"none"), standard = !lstrcmpW(how, L"standard");
    UINT_PTR type = standard ? FE_FONTSMOOTHINGSTANDARD : FE_FONTSMOOTHINGCLEARTYPE;
    if (!none && !standard && lstrcmpW(how, L"cleartype")) {
        say(L"smoothing none|standard|cleartype\n");
        return;
    }
    if (!none) SystemParametersInfoW(SPI_SETFONTSMOOTHINGTYPE, 0, (void *)type, SPIF_SENDCHANGE);
    SystemParametersInfoW(SPI_SETFONTSMOOTHING, !none, NULL, SPIF_SENDCHANGE);
    RedrawWindow(NULL, NULL, NULL,
                 RDW_INVALIDATE | RDW_ERASE | RDW_FRAME | RDW_ALLCHILDREN | RDW_UPDATENOW);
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

/* --- Text, as GDI measures and draws it --- */

/* Fonts the system names, for `text NAME TEXT`. */
static int system_font(const WCHAR *name, LOGFONTW *f) {
    static NONCLIENTMETRICSW m;
    static ICONMETRICSW im;
    m.cbSize = sizeof m;
    im.cbSize = sizeof im;
    if (!SystemParametersInfoW(SPI_GETNONCLIENTMETRICS, sizeof m, &m, 0) ||
        !SystemParametersInfoW(SPI_GETICONMETRICS, sizeof im, &im, 0))
        return 0;
    if (!lstrcmpW(name, L"caption")) *f = m.lfCaptionFont;
    else if (!lstrcmpW(name, L"smcaption")) *f = m.lfSmCaptionFont;
    else if (!lstrcmpW(name, L"menu")) *f = m.lfMenuFont;
    else if (!lstrcmpW(name, L"status")) *f = m.lfStatusFont;
    else if (!lstrcmpW(name, L"message")) *f = m.lfMessageFont;
    else if (!lstrcmpW(name, L"icon")) *f = im.lfFont;
    else return 0;
    return 1;
}

/* Draw text black on white into a 32-bit top-down DIB, at (PAD, PAD). */
#define PAD 8
static DWORD *draw_text(HDC dc, const WCHAR *s, int w, int h, UINT flags) {
    BITMAPINFO bi;
    DWORD *bits;
    HBITMAP bmp;
    RECT r = {PAD, PAD, w, h};
    memset(&bi, 0, sizeof bi);
    bi.bmiHeader.biSize = sizeof bi.bmiHeader;
    bi.bmiHeader.biWidth = w;
    bi.bmiHeader.biHeight = -h;
    bi.bmiHeader.biPlanes = 1;
    bi.bmiHeader.biBitCount = 32;
    bmp = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, (void **)&bits, NULL, 0);
    if (!bmp) return NULL;
    DeleteObject(SelectObject(dc, bmp));
    PatBlt(dc, 0, 0, w, h, WHITENESS);
    SetTextColor(dc, RGB(0, 0, 0));
    SetBkMode(dc, TRANSPARENT);
    DrawTextW(dc, s, -1, &r, DT_LEFT | DT_TOP | DT_SINGLELINE | flags);
    GdiFlush();
    return bits;
}

/* The box around pixels that differ from white (b NULL) or between a and b. */
static void say_box(const WCHAR *name, const DWORD *a, const DWORD *b, int w, int h) {
    int x, y, x0 = w, y0 = h, x1 = -1, y1 = -1;
    for (y = 0; y < h; y++)
        for (x = 0; x < w; x++) {
            DWORD p = a[y * w + x] & 0xffffff;
            if (b ? p == (b[y * w + x] & 0xffffff) : p == 0xffffff) continue;
            if (x < x0) x0 = x;
            if (y < y0) y0 = y;
            if (x > x1) x1 = x;
            if (y > y1) y1 = y;
        }
    if (x1 >= 0)
        say(L"%s %d,%d %dx%d\n", name, x0 - PAD, y0 - PAD, x1 - x0 + 1, y1 - y0 + 1);
}

/* `pixels FONT TEXT`: each row of the box drawn in, as its pixels' RRGGBB. */
static void say_pixels(const DWORD *a, int w, int h) {
    int x, y;
    say(L"pixels %d,%d %dx%d\n", -PAD, -PAD, w, h);
    for (y = 0; y < h; y++) {
        for (x = 0; x < w; x++) say(L"%06x", a[y * w + x] & 0xffffff);
        say(L"\n");
    }
}

static void cmd_text(int argc, WCHAR **argv, WCHAR **rest) {
    static LOGFONTW f;
    static WCHAR plain[1024], face[LF_FACESIZE];
    static char otm_buf[2048];
    static int dx[1024];
    OUTLINETEXTMETRICW *otm = (OUTLINETEXTMETRICW *)otm_buf;
    TEXTMETRICW tm;
    SIZE z;
    HDC dc;
    HFONT font, old;
    HTHEME t;
    int k, n, i, w, h, part, state, height, weight, italic;
    const WCHAR *s;
    WCHAR *q;

    memset(&f, 0, sizeof f);
    if (argc >= 3 && system_font(argv[1], &f)) {
        k = 2;
    } else if (argc >= 6 && !lstrcmpW(argv[1], L"theme") && parse_int(argv[3], &part) &&
               parse_int(argv[4], &state)) {
        t = open_theme(argv[2]);
        if (!t || FAILED(GetThemeFont(t, NULL, part, state, TMT_FONT, &f))) {
            if (t) CloseThemeData(t);
            say(L"error: no theme font for %s %d %d\n", argv[2], part, state);
            return;
        }
        CloseThemeData(t);
        k = 5;
    } else if (argc >= 6 && parse_int(argv[2], &height) && parse_int(argv[3], &weight) &&
               parse_int(argv[4], &italic)) {
        lstrcpynW(f.lfFaceName, argv[1], LF_FACESIZE);
        f.lfHeight = height;
        f.lfWeight = weight;
        f.lfItalic = (BYTE)italic;
        f.lfCharSet = DEFAULT_CHARSET;
        k = 5;
    } else {
        say(L"error: usage: text FONT TEXT, FONT one of: caption smcaption menu status "
            L"message icon; theme CLASS PART STATE; \"FACE\" HEIGHT WEIGHT ITALIC\n");
        return;
    }
    s = rest[k];

    /* The text without its mnemonic prefixes, as DrawText shows it. */
    for (n = 0, q = (WCHAR *)s; *q && n < 1023; q++) {
        if (*q == L'&' && q[1]) q++;
        plain[n++] = *q;
    }
    plain[n] = 0;

    dc = CreateCompatibleDC(NULL);
    font = CreateFontIndirectW(&f);
    old = SelectObject(dc, font);
    GetTextFaceW(dc, LF_FACESIZE, face);
    say(L"font \"%s\" height=%d weight=%d italic=%d\n", face, f.lfHeight, f.lfWeight,
        f.lfItalic);
    GetTextMetricsW(dc, &tm);
    say(L"metrics height=%d ascent=%d descent=%d internal-leading=%d external-leading=%d "
        L"ave-char-width=%d overhang=%d\n",
        tm.tmHeight, tm.tmAscent, tm.tmDescent, tm.tmInternalLeading, tm.tmExternalLeading,
        tm.tmAveCharWidth, tm.tmOverhang);
    if (GetOutlineTextMetricsW(dc, sizeof otm_buf, otm))
        say(L"outline underscore-size=%d underscore-position=%d strikeout-size=%u "
            L"strikeout-position=%d em=%u\n",
            otm->otmsUnderscoreSize, otm->otmsUnderscorePosition, otm->otmsStrikeoutSize,
            otm->otmsStrikeoutPosition, otm->otmEMSquare);
    GetTextExtentExPointW(dc, plain, n, 0, NULL, dx, &z);
    say(L"extent %dx%d\nadvances", z.cx, z.cy);
    for (i = 0; i < n; i++) say(L" %d", dx[i] - (i ? dx[i - 1] : 0));
    say(L"\n");

    /* Ink, from DrawText; the mnemonic's underline is what drawing the prefix adds. */
    w = z.cx + 2 * PAD + tm.tmHeight;
    h = tm.tmHeight + 2 * PAD;
    if (w > 4096) w = 4096;
    {
        static DWORD *a;
        DWORD *b;
        HDC dc2 = CreateCompatibleDC(NULL);
        HFONT old2 = SelectObject(dc2, font);
        a = draw_text(dc, s, w, h, DT_HIDEPREFIX);
        b = draw_text(dc2, s, w, h, 0);
        if (a) say_box(L"ink", a, NULL, w, h);
        if (a && !lstrcmpW(argv[0], L"pixels")) say_pixels(a, w, h);
        if (a && b) say_box(L"underline", b, a, w, h);
        SelectObject(dc2, old2);
        DeleteDC(dc2);
    }
    SelectObject(dc, old);
    DeleteObject(font);
    DeleteDC(dc);
}

/* --- Items inside a window: toolbar buttons, list-view items, menu items --- */

#ifndef MN_GETHMENU
#define MN_GETHMENU 0x01E1
#endif

static LRESULT send(HWND w, UINT msg, WPARAM wp, LPARAM lp) {
    DWORD_PTR r = 0;
    if (!SendMessageTimeoutW(w, msg, wp, lp, SMTO_ABORTIFHUNG, 2000, &r)) return -1;
    return (LRESULT)r;
}

/* Memory in the window's process, for messages that return data through a pointer. */
struct remote {
    HANDLE proc;
    char *mem;
};
#define REMOTE_SIZE 4096
#define REMOTE_TEXT 1024 /* offset of a text buffer of 1024 characters */

static int remote_open(struct remote *r, HWND w) {
    DWORD pid;
    GetWindowThreadProcessId(w, &pid);
    r->proc = OpenProcess(PROCESS_VM_OPERATION | PROCESS_VM_READ | PROCESS_VM_WRITE, FALSE, pid);
    if (!r->proc) return 0;
    r->mem = VirtualAllocEx(r->proc, NULL, REMOTE_SIZE, MEM_COMMIT, PAGE_READWRITE);
    if (r->mem) return 1;
    CloseHandle(r->proc);
    return 0;
}

static void remote_close(struct remote *r) {
    VirtualFreeEx(r->proc, r->mem, 0, MEM_RELEASE);
    CloseHandle(r->proc);
}

static void remote_get(struct remote *r, int off, void *buf, SIZE_T n) {
    SIZE_T done;
    if (!ReadProcessMemory(r->proc, r->mem + off, buf, n, &done)) memset(buf, 0, n);
}

static void remote_put(struct remote *r, int off, const void *buf, SIZE_T n) {
    SIZE_T done;
    WriteProcessMemory(r->proc, r->mem + off, buf, n, &done);
}

static void item_rect(HWND w, RECT *rc) {
    MapWindowPoints(w, NULL, (POINT *)rc, 2);
    say(L"%d,%d %dx%d", rc->left, rc->top, rc->right - rc->left, rc->bottom - rc->top);
}

static WCHAR text[1024];

static void toolbar_items(HWND w, struct remote *r) {
    int i, n = (int)send(w, TB_BUTTONCOUNT, 0, 0);
    TBBUTTON b;
    RECT rc;
    for (i = 0; i < n; i++) {
        if (!send(w, TB_GETBUTTON, i, (LPARAM)r->mem)) continue;
        remote_get(r, 0, &b, sizeof b);
        say(L"%d ", i);
        if (send(w, TB_GETITEMRECT, i, (LPARAM)r->mem)) {
            remote_get(r, 0, &rc, sizeof rc);
            item_rect(w, &rc);
        } else {
            say(L"-");
        }
        say(L" id=%d image=%d", b.idCommand, b.iBitmap);
        if (b.fsState & TBSTATE_HIDDEN) say(L" hidden");
        if (!(b.fsState & TBSTATE_ENABLED)) say(L" disabled");
        if (b.fsState & TBSTATE_CHECKED) say(L" checked");
        if (b.fsState & TBSTATE_PRESSED) say(L" pressed");
        if (b.fsStyle & BTNS_SEP) say(L" separator");
        if (send(w, TB_GETBUTTONTEXTW, b.idCommand, (LPARAM)(r->mem + REMOTE_TEXT)) > 0) {
            remote_get(r, REMOTE_TEXT, text, sizeof text);
            text[1023] = 0;
            say(L" \"%s\"", text);
        }
        say(L"\n");
    }
    if ((int)send(w, TB_GETHOTITEM, 0, 0) >= 0) say(L"hot %d\n", (int)send(w, TB_GETHOTITEM, 0, 0));
}

static void say_named_color(const WCHAR *name, COLORREF c) {
    say(L" %s ", name);
    if (c == CLR_NONE) say(L"none");
    else say_color(c);
}

/* A header's columns: each its rect, format (HDF_SORTUP 0x400, HDF_SORTDOWN 0x200) and text. */
static int header_items(HWND w, struct remote *r) {
    int i, n = (int)send(w, HDM_GETITEMCOUNT, 0, 0);
    HDITEMW in;
    RECT rc;
    for (i = 0; i < n; i++) {
        say(L"column %d ", i);
        if (send(w, HDM_GETITEMRECT, i, (LPARAM)r->mem)) {
            remote_get(r, 0, &rc, sizeof rc);
            item_rect(w, &rc);
        }
        memset(&in, 0, sizeof in);
        in.mask = HDI_TEXT | HDI_FORMAT | HDI_IMAGE;
        in.pszText = (WCHAR *)(r->mem + REMOTE_TEXT);
        in.cchTextMax = 1024;
        remote_put(r, 0, &in, sizeof in);
        if (send(w, HDM_GETITEMW, i, (LPARAM)r->mem)) {
            remote_get(r, 0, &in, sizeof in);
            remote_get(r, REMOTE_TEXT, text, sizeof text);
            text[1023] = 0;
            say(L" format %x \"%s\"", (UINT)in.fmt, text);
        }
        say(L"\n");
    }
    return n;
}

#ifndef LVM_GETGROUPINFO
#define LVM_GETGROUPINFO (LVM_FIRST + 149)
#define LVM_GETGROUPMETRICS (LVM_FIRST + 156)
#define LVM_ISGROUPVIEWENABLED (LVM_FIRST + 175)
#endif

/* comctl32 6.0's own, whatever size the headers' have. */
struct group {
    UINT size, mask;
    WCHAR *header;
    int header_max;
    WCHAR *footer;
    int footer_max, id;
    UINT state_mask, state, align;
};
struct group_metrics {
    UINT size, mask, left, top, right, bottom;
    COLORREF colors[6];
};

/* The group of an item, or -1. */
static int item_group(HWND w, struct remote *r, int i) {
    LVITEMW it;
    memset(&it, 0, sizeof it);
    it.mask = LVIF_GROUPID;
    it.iItem = i;
    remote_put(r, 0, &it, sizeof it);
    if (!send(w, LVM_GETITEMW, 0, (LPARAM)r->mem)) return -1;
    remote_get(r, 0, &it, sizeof it);
    return it.iGroupId;
}

/* The metrics of a list view in groups, and each group that an item is in. */
static void listview_groups(HWND w, struct remote *r, int n) {
    struct group_metrics m;
    struct group g;
    int i, j, id;
    memset(&m, 0, sizeof m);
    m.size = sizeof m;
    m.mask = 7; /* LVGMF_BORDERSIZE | LVGMF_BORDERCOLOR | LVGMF_TEXTCOLOR */
    remote_put(r, 0, &m, sizeof m);
    send(w, LVM_GETGROUPMETRICS, 0, (LPARAM)r->mem);
    remote_get(r, 0, &m, sizeof m);
    say(L"groups border %d,%d %d,%d", m.left, m.top, m.right, m.bottom);
    say_named_color(L"top", m.colors[1]);
    say_named_color(L"header", m.colors[4]);
    say(L"\n");
    for (i = 0; i < n; i++) {
        id = item_group(w, r, i);
        for (j = 0; j < i && item_group(w, r, j) != id; j++) {}
        if (id == -1 || j < i) continue;
        memset(&g, 0, sizeof g);
        g.size = sizeof g;
        g.mask = 0x1d; /* LVGF_HEADER | LVGF_STATE | LVGF_ALIGN | LVGF_GROUPID */
        g.header = (WCHAR *)(r->mem + REMOTE_TEXT);
        g.header_max = 1024;
        remote_put(r, 0, &g, sizeof g);
        memset(text, 0, sizeof text);
        remote_put(r, REMOTE_TEXT, text, sizeof text);
        if ((int)send(w, LVM_GETGROUPINFO, id, (LPARAM)r->mem) < 0) continue;
        remote_get(r, 0, &g, sizeof g);
        /* It may give its own pointer rather than fill the buffer. */
        if (g.header && g.header != (WCHAR *)(r->mem + REMOTE_TEXT)) {
            SIZE_T done;
            memset(text, 0, sizeof text);
            ReadProcessMemory(r->proc, g.header, text, 256, &done);
        } else {
            remote_get(r, REMOTE_TEXT, text, sizeof text);
        }
        text[1023] = 0;
        say(L"group %d state %x align %x \"%s\"\n", id, g.state, g.align, text);
    }
}

static void listview_items(HWND w, struct remote *r) {
    static const int parts[] = {LVIR_BOUNDS, LVIR_ICON, LVIR_LABEL};
    static const WCHAR *names[] = {L"", L" icon ", L" label "};
    int i, j, n = (int)send(w, LVM_GETITEMCOUNT, 0, 0), columns = 1, grouped;
    DWORD sp = (DWORD)send(w, LVM_GETITEMSPACING, FALSE, 0);
    LVITEMW it;
    RECT rc;
    UINT st;
    POINT o;
    /* The view: its large-icon spacing, scroll origin, colours and styles. */
    say(L"view %d spacing %dx%d", (int)send(w, LVM_GETVIEW, 0, 0), LOWORD(sp), HIWORD(sp));
    if (send(w, LVM_GETORIGIN, 0, (LPARAM)r->mem)) {
        remote_get(r, 0, &o, sizeof o);
        say(L" origin %d,%d", o.x, o.y);
    }
    say_named_color(L"bk", (COLORREF)send(w, LVM_GETBKCOLOR, 0, 0));
    say_named_color(L"text", (COLORREF)send(w, LVM_GETTEXTCOLOR, 0, 0));
    say_named_color(L"textbk", (COLORREF)send(w, LVM_GETTEXTBKCOLOR, 0, 0));
    say(L" style %08x exstyle %08x\n", (UINT)GetWindowLongW(w, GWL_STYLE),
        (UINT)send(w, LVM_GETEXTENDEDLISTVIEWSTYLE, 0, 0));
    /* In details, its columns, and below each item's text in them. */
    if (send(w, LVM_GETVIEW, 0, 0) == LV_VIEW_DETAILS)
        columns = header_items((HWND)send(w, LVM_GETHEADER, 0, 0), r);
    grouped = send(w, LVM_ISGROUPVIEWENABLED, 0, 0) > 0;
    if (grouped) listview_groups(w, r, n);
    for (i = 0; i < n; i++) {
        say(L"%d ", i);
        for (j = 0; j < 3; j++) {
            say(L"%s", names[j]);
            rc.left = parts[j];
            remote_put(r, 0, &rc, sizeof rc);
            if (send(w, LVM_GETITEMRECT, i, (LPARAM)r->mem)) {
                remote_get(r, 0, &rc, sizeof rc);
                item_rect(w, &rc);
            } else {
                say(L"-");
            }
        }
        st = (UINT)send(w, LVM_GETITEMSTATE, i, LVIS_SELECTED | LVIS_FOCUSED | LVIS_CUT);
        if (st & LVIS_SELECTED) say(L" selected");
        if (st & LVIS_FOCUSED) say(L" focused");
        if (st & LVIS_CUT) say(L" cut");
        if (grouped) say(L" group %d", item_group(w, r, i));
        for (j = 0; j < columns; j++) {
            memset(&it, 0, sizeof it);
            it.iSubItem = j;
            it.pszText = (WCHAR *)(r->mem + REMOTE_TEXT);
            it.cchTextMax = 1024;
            remote_put(r, 0, &it, sizeof it);
            if (send(w, LVM_GETITEMTEXTW, i, (LPARAM)r->mem) > 0) {
                remote_get(r, REMOTE_TEXT, text, sizeof text);
                text[1023] = 0;
                say(L" \"%s\"", text);
            } else if (columns > 1) {
                say(L" \"\"");
            }
        }
        say(L"\n");
    }
}

/* A tree view's items that aren't inside a collapsed one, indented by their depth: each its
 * label's rect, if it's in view, or "-". */
static void treeview_items(HWND w, struct remote *r) {
    HTREEITEM it = (HTREEITEM)send(w, TVM_GETNEXTITEM, TVGN_ROOT, 0), up, next;
    TVITEMW in;
    RECT rc, client;
    int i, depth = 0;
    say(L"indent %d item height %d style %08x\n", (int)send(w, TVM_GETINDENT, 0, 0),
        (int)send(w, TVM_GETITEMHEIGHT, 0, 0), (UINT)GetWindowLongW(w, GWL_STYLE));
    GetClientRect(w, &client);
    while (it) {
        for (i = 0; i < depth; i++) say(L"  ");
        /* The item goes where the rect comes back. */
        remote_put(r, 0, &it, sizeof it);
        if (send(w, TVM_GETITEMRECT, TRUE, (LPARAM)r->mem) > 0) {
            remote_get(r, 0, &rc, sizeof rc);
            if (rc.top < client.bottom && rc.bottom > 0) item_rect(w, &rc);
            else say(L"-");
        } else {
            say(L"-");
        }
        memset(&in, 0, sizeof in);
        in.mask = TVIF_HANDLE | TVIF_TEXT | TVIF_STATE | TVIF_IMAGE | TVIF_CHILDREN;
        in.hItem = it;
        in.stateMask = ~0u;
        in.pszText = (WCHAR *)(r->mem + REMOTE_TEXT);
        in.cchTextMax = 1024;
        remote_put(r, 0, &in, sizeof in);
        if (send(w, TVM_GETITEMW, 0, (LPARAM)r->mem) > 0) {
            remote_get(r, 0, &in, sizeof in);
            remote_get(r, REMOTE_TEXT, text, sizeof text);
            text[1023] = 0;
            say(L" image=%d", in.iImage);
            if (in.cChildren) say(in.state & TVIS_EXPANDED ? L" expanded" : L" collapsed");
            if (in.state & TVIS_SELECTED) say(L" selected");
            if (in.state & TVIS_CUT) say(L" cut");
            if (in.state & TVIS_OVERLAYMASK) say(L" overlay=%d", (in.state >> 8) & 15);
            say(L" \"%s\"", text);
        }
        say(L"\n");
        next = in.state & TVIS_EXPANDED
                   ? (HTREEITEM)send(w, TVM_GETNEXTITEM, TVGN_CHILD, (LPARAM)it)
                   : NULL;
        if (next) depth++;
        for (up = it; !next && up; depth -= !next) {
            next = (HTREEITEM)send(w, TVM_GETNEXTITEM, TVGN_NEXT, (LPARAM)up);
            if (!next) up = (HTREEITEM)send(w, TVM_GETNEXTITEM, TVGN_PARENT, (LPARAM)up);
        }
        it = next;
    }
}

static void tab_items(HWND w, struct remote *r) {
    int i, n = (int)send(w, TCM_GETITEMCOUNT, 0, 0);
    int sel = (int)send(w, TCM_GETCURSEL, 0, 0), focus = (int)send(w, TCM_GETCURFOCUS, 0, 0);
    TCITEMW it;
    RECT rc;
    /* The display area: the window's rect, less the tabs and the pane's border. */
    GetWindowRect(w, &rc);
    MapWindowPoints(NULL, w, (POINT *)&rc, 2);
    remote_put(r, 0, &rc, sizeof rc);
    send(w, TCM_ADJUSTRECT, FALSE, (LPARAM)r->mem);
    remote_get(r, 0, &rc, sizeof rc);
    say(L"display ");
    item_rect(w, &rc);
    say(L"\n");
    for (i = 0; i < n; i++) {
        say(L"%d ", i);
        if (send(w, TCM_GETITEMRECT, i, (LPARAM)r->mem)) {
            remote_get(r, 0, &rc, sizeof rc);
            item_rect(w, &rc);
        } else {
            say(L"-");
        }
        if (i == sel) say(L" selected");
        if (i == focus) say(L" focused");
        memset(&it, 0, sizeof it);
        it.mask = TCIF_TEXT;
        it.pszText = (WCHAR *)(r->mem + REMOTE_TEXT);
        it.cchTextMax = 1024;
        remote_put(r, 0, &it, sizeof it);
        if (send(w, TCM_GETITEMW, i, (LPARAM)r->mem)) {
            remote_get(r, REMOTE_TEXT, text, sizeof text);
            text[1023] = 0;
            say(L" \"%s\"", text);
        }
        say(L"\n");
    }
}

static void menu_items(HWND w) {
    HMENU m = (HMENU)send(w, MN_GETHMENU, 0, 0);
    int i, n;
    RECT rc;
    UINT st, def;
    if (!m || m == (HMENU)-1) {
        say(L"error: no menu in this window\n");
        return;
    }
    n = GetMenuItemCount(m);
    def = GetMenuDefaultItem(m, TRUE, 0);
    for (i = 0; i < n; i++) {
        say(L"%d ", i);
        if (GetMenuItemRect(NULL, m, i, &rc))
            say(L"%d,%d %dx%d", rc.left, rc.top, rc.right - rc.left, rc.bottom - rc.top);
        else
            say(L"-");
        st = GetMenuState(m, i, MF_BYPOSITION);
        /* A submenu's item count is in the high byte, where MF_SEPARATOR would be. */
        if (st & MF_POPUP) st &= 0xff;
        if (st & MF_SEPARATOR) st = MF_SEPARATOR;
        if (st & MF_SEPARATOR) say(L" separator");
        if (st & MF_GRAYED) say(L" grayed");
        else if (st & MF_DISABLED) say(L" disabled");
        if (st & MF_CHECKED) say(L" checked");
        if (st & MF_HILITE) say(L" hilite");
        if ((UINT)i == def) say(L" default");
        if (st & MF_POPUP) say(L" submenu");
        if (st & MF_OWNERDRAW) say(L" ownerdraw");
        if (GetMenuStringW(m, i, text, 1024, MF_BYPOSITION) > 0) say(L" \"%s\"", text);
        say(L"\n");
    }
}

static void cmd_foreground(int argc, WCHAR **argv) {
    int h;
    HWND w = NULL, next;
    if (argc >= 2 && parse_int(argv[1], &h)) w = (HWND)(UINT_PTR)h;
    else if (argc >= 2)
        while ((next = FindWindowExW(NULL, w, argv[1], NULL))) w = next;
    if (!w || !IsWindow(w)) {
        say(L"error: usage: foreground HWND|CLASS\n");
        return;
    }
    say(SetForegroundWindow(w) ? L"allowed\n" : L"refused\n");
}

/* Put a window's corner somewhere: XP cascades new ones, each to another place. */
static void cmd_move(int argc, WCHAR **argv) {
    int h, x, y;
    HWND w = NULL;
    if (argc >= 4 && parse_int(argv[2], &x) && parse_int(argv[3], &y))
        w = parse_int(argv[1], &h) ? (HWND)(UINT_PTR)h : FindWindowW(argv[1], NULL);
    if (!w || !SetWindowPos(w, NULL, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE))
        say(L"error: usage: move HWND|CLASS X Y\n");
}

/* The Start menu's My Recent Documents, as opening documents from Explorer fills it. "add"
 * makes each PATH (a folder if it ends in a backslash, else an empty file) and adds it, in
 * order, the last the most recent. "clear" empties the list, as XP's own Clear List does, then
 * deletes DIR's files and DIR. */
static void cmd_recent(int argc, WCHAR **argv) {
    int i;
    if (argc >= 2 && !lstrcmpW(argv[1], L"clear")) {
        SHAddToRecentDocs(SHARD_PATHW, NULL);
        if (argc >= 3) {
            WCHAR pattern[MAX_PATH], path[MAX_PATH];
            WIN32_FIND_DATAW d;
            HANDLE f;
            wsprintfW(pattern, L"%s\\*", argv[2]);
            f = FindFirstFileW(pattern, &d);
            if (f != INVALID_HANDLE_VALUE) {
                do {
                    wsprintfW(path, L"%s\\%s", argv[2], d.cFileName);
                    if (d.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY) {
                        if (d.cFileName[0] != L'.') RemoveDirectoryW(path);
                    } else DeleteFileW(path);
                } while (FindNextFileW(f, &d));
                FindClose(f);
            }
            RemoveDirectoryW(argv[2]);
        }
        say(L"cleared\n");
        return;
    }
    if (argc < 3 || lstrcmpW(argv[1], L"add")) {
        say(L"error: usage: recent add PATH... | recent clear [DIR]\n");
        return;
    }
    for (i = 2; i < argc; i++) {
        int n = lstrlenW(argv[i]);
        if (n && argv[i][n - 1] == L'\\') {
            argv[i][n - 1] = 0;
            CreateDirectoryW(argv[i], NULL);
        } else {
            HANDLE f = CreateFileW(argv[i], GENERIC_WRITE, 0, NULL, OPEN_ALWAYS, 0, NULL);
            if (f == INVALID_HANDLE_VALUE) {
                say(L"error: cannot make %s\n", argv[i]);
                return;
            }
            CloseHandle(f);
        }
        SHAddToRecentDocs(SHARD_PATHW, argv[i]);
        /* Each a moment later than the last, so their order is the one given. */
        Sleep(50);
    }
    say(L"added %d\n", argc - 2);
}

/* The user's mail program, for Send To's Mail Recipient: "on" makes it xpmail.dll (mail.c), from
 * our CD, "log" prints what it was given and empties the log, "off" puts everything back. XP's
 * own choice, for all users, stays as it is: the user's goes before it. */
static void cmd_mail(int argc, WCHAR **argv) {
    static const WCHAR clients[] = L"Software\\Clients\\Mail";
    static const WCHAR ours[] = L"Software\\Clients\\Mail\\xpmail";
    static const WCHAR log[] = L"C:\\xpmail.log";
    const WCHAR *what = argc > 1 ? argv[1] : L"";
    HKEY key;
    if (!lstrcmpW(what, L"on")) {
        WCHAR dll[MAX_PATH], was[64] = L"";
        LONG size = sizeof was, n = GetModuleFileNameW(NULL, dll, MAX_PATH);
        if (!RegQueryValueW(HKEY_CURRENT_USER, clients, was, &size) && was[0] &&
            lstrcmpW(was, L"xpmail")) {
            say(L"error: the user has a mail program already: %s\n", was);
            return;
        }
        while (n && dll[n - 1] != L'\\') n--;
        lstrcpyW(dll + n, L"xpmail.dll");
        if (RegCreateKeyW(HKEY_LOCAL_MACHINE, ours, &key)) {
            say(L"error: cannot register it\n");
            return;
        }
        RegSetValueExW(key, L"DLLPath", 0, REG_SZ, (BYTE *)dll, (lstrlenW(dll) + 1) * 2);
        RegCloseKey(key);
        RegSetValueW(HKEY_CURRENT_USER, clients, REG_SZ, L"xpmail", 0);
        say(L"on\n");
    } else if (!lstrcmpW(what, L"off")) {
        RegDeleteKeyW(HKEY_LOCAL_MACHINE, ours);
        if (!RegOpenKeyExW(HKEY_CURRENT_USER, clients, 0, KEY_SET_VALUE, &key)) {
            RegDeleteValueW(key, NULL);
            RegCloseKey(key);
        }
        DeleteFileW(log);
        say(L"off\n");
    } else if (!lstrcmpW(what, L"log")) {
        HANDLE f = CreateFileW(log, GENERIC_READ, 0, NULL, OPEN_EXISTING, 0, NULL);
        char buf[512];
        DWORD n;
        if (f == INVALID_HANDLE_VALUE) return;
        while (ReadFile(f, buf, sizeof buf, &n, NULL) && n) put(buf, n);
        CloseHandle(f);
        DeleteFileW(log);
    } else say(L"error: usage: mail on | log | off\n");
}

/* A message box, in a thread of its own as it blocks: "message FLAGS "TITLE" TEXT", FLAGS as
 * MessageBox takes them (0x24: Yes and No, the question mark) and "\n" in TEXT a new line.
 * Close it with the keyboard, or "message close". */
static struct {
    UINT flags;
    WCHAR title[256], text[1024];
} message;

static DWORD WINAPI message_thread(void *unused) {
    (void)unused;
    MessageBoxW(NULL, message.text, message.title, message.flags | MB_SETFOREGROUND);
    return 0;
}

static void cmd_message(int argc, WCHAR **argv, WCHAR **rest) {
    int flags, i;
    HWND w = NULL;
    WCHAR *from, *to = message.text;
    if (argc == 2 && !lstrcmpW(argv[1], L"close")) {
        w = FindWindowW(L"#32770", message.title);
        if (w) EndDialog(w, 0), PostMessageW(w, WM_COMMAND, IDOK, 0);
        say(w ? L"closed\n" : L"error: no message box\n");
        return;
    }
    if (argc < 4 || !parse_int(argv[1], &flags)) {
        say(L"error: usage: message FLAGS \"TITLE\" TEXT | message close\n");
        return;
    }
    message.flags = flags;
    lstrcpynW(message.title, argv[2], 256);
    for (from = rest[3]; *from; from++) {
        if (from[0] == L'\\' && from[1] == L'n') *to++ = L'\n', from++;
        else *to++ = *from;
    }
    *to = 0;
    CloseHandle(CreateThread(NULL, 0, message_thread, NULL, 0, NULL));
    for (i = 0; i < 100 && !w; i++) {
        Sleep(20);
        w = FindWindowW(L"#32770", message.title);
        if (w && !IsWindowVisible(w)) w = NULL;
    }
    if (w) tree_depth = 0, tree(w);
    else say(L"error: no message box\n");
}

/* A list box's visible items: its messages need no memory of its own process. */
static void listbox_items(HWND w) {
    int i, count = (int)send(w, LB_GETCOUNT, 0, 0), selected = (int)send(w, LB_GETCURSEL, 0, 0);
    DWORD style = GetWindowLongW(w, GWL_STYLE);
    RECT client;
    GetClientRect(w, &client);
    say(L"%d items, top %d, caret %d\n", count, (int)send(w, LB_GETTOPINDEX, 0, 0),
        (int)send(w, LB_GETCARETINDEX, 0, 0));
    for (i = 0; i < count; i++) {
        RECT rc, seen;
        if (send(w, LB_GETITEMRECT, i, (LPARAM)&rc) == LB_ERR) continue;
        if (!IntersectRect(&seen, &rc, &client)) continue;
        say(L"%d ", i);
        item_rect(w, &rc);
        if (i == selected) say(L" selected");
        /* An owner-drawn one's text is its program's own data. */
        if (!(style & (LBS_OWNERDRAWFIXED | LBS_OWNERDRAWVARIABLE)) || (style & LBS_HASSTRINGS)) {
            if (send(w, LB_GETTEXTLEN, i, 0) < 1024 && send(w, LB_GETTEXT, i, (LPARAM)text) >= 0)
                say(L" \"%s\"", text);
        }
        say(L"\n");
    }
}

static void cmd_items(int argc, WCHAR **argv) {
    static WCHAR cls[64];
    struct remote r;
    HWND w;
    int h;
    if (argc < 2 || !parse_int(argv[1], &h) || !IsWindow((HWND)(UINT_PTR)h)) {
        say(L"error: usage: items HWND\n");
        return;
    }
    w = (HWND)(UINT_PTR)h;
    GetClassNameW(w, cls, 64);
    if (!lstrcmpW(cls, L"#32768")) {
        menu_items(w);
        return;
    }
    if (!lstrcmpW(cls, L"ListBox") || !lstrcmpW(cls, L"ComboLBox")) {
        listbox_items(w);
        return;
    }
    if (lstrcmpW(cls, L"ToolbarWindow32") && lstrcmpW(cls, L"SysListView32") &&
        lstrcmpW(cls, L"SysTabControl32") && lstrcmpW(cls, L"SysTreeView32") &&
        lstrcmpW(cls, L"SysHeader32")) {
        say(L"error: items reads ToolbarWindow32, SysListView32, SysTabControl32, SysTreeView32, "
            L"SysHeader32, ListBox, ComboLBox and menus (#32768), not %s\n",
            cls);
        return;
    }
    if (!remote_open(&r, w)) {
        say(L"error: can't open the window's process\n");
        return;
    }
    if (cls[0] == L'T') toolbar_items(w, &r);
    else if (!lstrcmpW(cls, L"SysTabControl32")) tab_items(w, &r);
    else if (!lstrcmpW(cls, L"SysTreeView32")) treeview_items(w, &r);
    else if (!lstrcmpW(cls, L"SysHeader32")) header_items(w, &r);
    else listview_items(w, &r);
    remote_close(&r);
}

/* --- Controls --- */

/* Windows of common controls at fixed values, for the GTK and Qt themes to be compared with
 * (dev/vm/gtk-test.py controls and dev/vm/qt-test.py controls lay out the same). Each set is a
 * window with a client area of 330x175. Its own thread runs the window, as the main one waits
 * on the serial port. Positions are in the client area. */
enum { SET_BARS, SET_COMBO, SET_TABS, SET_SPIN, SET_SLIDERS, SET_LIST, SET_TREE, SET_TABS_SIDE,
       SET_TOOLBAR, SET_COUNT };
static const WCHAR *const control_sets[SET_COUNT] = {L"bars", L"combo", L"tabs", L"spin",
                                                     L"sliders", L"list", L"tree", L"tabs-side",
                                                     L"toolbar"};

static const struct {
    int set;
    const WCHAR *cls;
    DWORD style;
    int x, y, w, h;
    /* A scroll bar's range is 0..max; a progress bar's 0..100, its page 0. A combo box's pos is
     * its selected item, its max 1 to disable it, its h the dropped list's bottom. A tab
     * control's page is its number of tabs, its pos the selected one, its max 1 to disable it.
     * An up-down control (an edit's buddy) and a trackbar are 0..10, a trackbar's page the
     * ticks' frequency, max 1 to disable them. A list's or tree's pos is its selected item, its
     * page 1 to give its items icons, 2 to give it the focus too, its max 1 to disable it. A
     * tool bar's page is its row of tool_buttons, its pos 1 to put it in the rebar before it, on
     * a line of its own, 2 on the line of the bar before, and its max its band's width. */
    int max, page, pos;
} controls[] = {
    {SET_BARS, L"SCROLLBAR", SBS_VERT, 10, 10, 17, 150, 99, 20, 30},
    {SET_BARS, L"SCROLLBAR", SBS_VERT, 37, 10, 17, 150, 0, 1, 0}, /* nothing to scroll: disabled */
    {SET_BARS, L"SCROLLBAR", SBS_VERT, 64, 10, 17, 150, 999, 10, 500}, /* the smallest thumb */
    {SET_BARS, L"SCROLLBAR", SBS_HORZ, 91, 10, 200, 17, 99, 20, 30},
    {SET_BARS, L"SCROLLBAR", SBS_HORZ, 91, 37, 200, 17, 0, 1, 0},
    {SET_BARS, L"SCROLLBAR", SBS_HORZ, 91, 64, 200, 17, 999, 10, 500},
    {SET_BARS, PROGRESS_CLASSW, 0, 91, 91, 200, 18, 0, 0, 0},
    {SET_BARS, PROGRESS_CLASSW, 0, 91, 119, 200, 18, 0, 0, 37},
    {SET_BARS, PROGRESS_CLASSW, 0, 91, 147, 200, 18, 0, 0, 100},
    {SET_BARS, PROGRESS_CLASSW, PBS_VERTICAL, 301, 10, 18, 150, 0, 0, 37},
    /* Combo boxes in Tahoma 8pt, with an edit and without (a drop-down list), enabled and
     * disabled; the last has the keyboard focus. */
    {SET_COMBO, WC_COMBOBOXW, CBS_DROPDOWN, 10, 10, 150, 100, 0, 0, 0},
    {SET_COMBO, WC_COMBOBOXW, CBS_DROPDOWNLIST, 10, 41, 150, 100, 0, 0, 1},
    {SET_COMBO, WC_COMBOBOXW, CBS_DROPDOWN, 170, 10, 150, 100, 1, 0, 0},
    {SET_COMBO, WC_COMBOBOXW, CBS_DROPDOWNLIST, 170, 41, 150, 100, 1, 0, 1},
    {SET_COMBO, WC_COMBOBOXW, CBS_DROPDOWNLIST, 10, 72, 150, 100, 0, 0, 2},
    /* Tab controls in Tahoma 8pt, each with a page on its display area as a property sheet's
     * (a dialog with the tab's texture): the middle, first and last tab selected, the last
     * control disabled. */
    {SET_TABS, WC_TABCONTROLW, WS_CLIPSIBLINGS, 10, 10, 310, 75, 0, 3, 1},
    {SET_TABS, WC_TABCONTROLW, WS_CLIPSIBLINGS, 10, 92, 150, 73, 0, 2, 0},
    {SET_TABS, WC_TABCONTROLW, WS_CLIPSIBLINGS, 170, 92, 150, 73, 1, 2, 1},
    /* Tab controls with their tabs at the bottom, on the left and on the right. */
    {SET_TABS_SIDE, WC_TABCONTROLW, WS_CLIPSIBLINGS | TCS_BOTTOM, 10, 10, 170, 73, 0, 3, 1},
    {SET_TABS_SIDE, WC_TABCONTROLW, WS_CLIPSIBLINGS | TCS_BOTTOM, 10, 92, 170, 73, 0, 2, 0},
    {SET_TABS_SIDE, WC_TABCONTROLW, WS_CLIPSIBLINGS | TCS_VERTICAL | TCS_MULTILINE,
     190, 5, 60, 165, 0, 3, 1},
    {SET_TABS_SIDE, WC_TABCONTROLW, WS_CLIPSIBLINGS | TCS_VERTICAL | TCS_RIGHT | TCS_MULTILINE,
     260, 5, 60, 165, 0, 3, 1},
    /* Edits in Tahoma 8pt with an up-down control inside their right edge, as a property
     * sheet's: between its limits, at the upper one, disabled, and taller. */
    {SET_SPIN, UPDOWN_CLASSW, 0, 10, 10, 60, 20, 0, 0, 5},
    {SET_SPIN, UPDOWN_CLASSW, 0, 90, 10, 60, 20, 0, 0, 10},
    {SET_SPIN, UPDOWN_CLASSW, 0, 170, 10, 60, 20, 1, 0, 5},
    {SET_SPIN, UPDOWN_CLASSW, 0, 10, 50, 60, 23, 0, 0, 5},
    {SET_SPIN, UPDOWN_CLASSW, 0, 90, 50, 100, 31, 0, 0, 0},
    /* Trackbars, across with ticks below, above, on both sides and none, one disabled; and
     * down with ticks right, left and none. */
    {SET_SLIDERS, TRACKBAR_CLASSW, TBS_AUTOTICKS, 10, 10, 150, 30, 0, 1, 3},
    {SET_SLIDERS, TRACKBAR_CLASSW, TBS_AUTOTICKS | TBS_TOP, 170, 10, 150, 30, 0, 1, 7},
    {SET_SLIDERS, TRACKBAR_CLASSW, TBS_AUTOTICKS | TBS_BOTH, 10, 50, 150, 40, 0, 2, 0},
    {SET_SLIDERS, TRACKBAR_CLASSW, TBS_BOTH | TBS_NOTICKS, 170, 50, 150, 30, 0, 1, 10},
    {SET_SLIDERS, TRACKBAR_CLASSW, TBS_AUTOTICKS, 10, 100, 150, 30, 1, 1, 3},
    {SET_SLIDERS, TRACKBAR_CLASSW, TBS_BOTH | TBS_NOTICKS, 10, 140, 150, 30, 1, 1, 3},
    {SET_SLIDERS, TRACKBAR_CLASSW, TBS_AUTOTICKS | TBS_VERT, 180, 90, 30, 80, 0, 1, 3},
    {SET_SLIDERS, TRACKBAR_CLASSW, TBS_AUTOTICKS | TBS_VERT | TBS_LEFT, 230, 90, 30, 80, 0, 1, 7},
    {SET_SLIDERS, TRACKBAR_CLASSW, TBS_VERT | TBS_BOTH | TBS_NOTICKS, 280, 90, 30, 80, 0, 1, 5},
    /* List views with a header, in Tahoma 8pt: a selection without the focus; disabled; with
     * icons, whole rows selected and the focus, and items enough to scroll; and a list box. */
    {SET_LIST, WC_LISTVIEWW, LVS_REPORT | LVS_SHOWSELALWAYS, 10, 10, 190, 75, 0, 0, 1},
    {SET_LIST, WC_LISTVIEWW, LVS_REPORT | LVS_SHOWSELALWAYS, 210, 10, 110, 75, 1, 0, 1},
    {SET_LIST, WC_LISTVIEWW, LVS_REPORT | LVS_SHOWSELALWAYS, 10, 95, 190, 70, 0, 2, 1},
    {SET_LIST, WC_LISTBOXW, LBS_NOINTEGRALHEIGHT, 210, 95, 110, 70, 0, 0, 1},
    /* Tree views in Tahoma 8pt, with lines and buttons: a selection without the focus; with
     * icons and the focus; and disabled. */
    {SET_TREE, WC_TREEVIEWW, TVS_HASLINES | TVS_HASBUTTONS | TVS_LINESATROOT | TVS_SHOWSELALWAYS,
     10, 10, 140, 118, 0, 0, 1},
    {SET_TREE, WC_TREEVIEWW, TVS_HASLINES | TVS_HASBUTTONS | TVS_LINESATROOT | TVS_SHOWSELALWAYS,
     160, 10, 160, 118, 0, 2, 1},
    {SET_TREE, WC_TREEVIEWW, TVS_HASLINES | TVS_HASBUTTONS | TVS_LINESATROOT | TVS_SHOWSELALWAYS,
     10, 138, 140, 27, 1, 0, 0},
    /* A rebar of flat tool bars with 16px icons: icons alone, and on the same line one too long
     * for its band, with a chevron; then text beside the icons; and two tool bars on the window, with text below the icons and with text alone. */
    {SET_TOOLBAR, REBARCLASSNAMEW, RBS_VARHEIGHT | RBS_BANDBORDERS, 0, 0, 330, 63, 0, 0, 0},
    {SET_TOOLBAR, TOOLBARCLASSNAMEW, TBSTYLE_LIST, 0, 0, 0, 0, 200, 0, 1},
    {SET_TOOLBAR, TOOLBARCLASSNAMEW, TBSTYLE_LIST, 0, 0, 0, 0, 130, 4, 2},
    {SET_TOOLBAR, TOOLBARCLASSNAMEW, TBSTYLE_LIST, 0, 0, 0, 0, 330, 1, 1},
    {SET_TOOLBAR, TOOLBARCLASSNAMEW, 0, 10, 75, 310, 46, 0, 2, 0},
    {SET_TOOLBAR, TOOLBARCLASSNAMEW, TBSTYLE_LIST, 10, 135, 310, 30, 0, 3, 0},
};
/* The buttons of each tool bar: their text (shown but in the first, where it's the tooltip;
 * NULL ends the row, "" is a separator), whether they have an icon, their style and state. */
static const struct {
    const WCHAR *text;
    int icon;
    BYTE style, state;
} tool_buttons[][9] = {
    {{L"New", 1, 0, TBSTATE_ENABLED},
     {L"Open", 1, 0, 0},
     {L"", 0, BTNS_SEP, 0},
     {L"Bold", 1, BTNS_CHECK, TBSTATE_ENABLED | TBSTATE_CHECKED},
     {L"Italic", 1, BTNS_CHECK, TBSTATE_CHECKED},
     {L"", 0, BTNS_SEP, 0},
     {L"Back", 1, BTNS_DROPDOWN, TBSTATE_ENABLED},
     {L"Views", 1, BTNS_WHOLEDROPDOWN, TBSTATE_ENABLED}},
    {{L"Search", 1, BTNS_SHOWTEXT, TBSTATE_ENABLED},
     {L"Folders", 1, BTNS_SHOWTEXT | BTNS_CHECK, TBSTATE_ENABLED | TBSTATE_CHECKED},
     {L"", 0, BTNS_SEP, 0},
     {L"Copy", 1, BTNS_SHOWTEXT, 0},
     {L"Back", 1, BTNS_SHOWTEXT | BTNS_DROPDOWN, TBSTATE_ENABLED}},
    {{L"Search", 1, 0, TBSTATE_ENABLED},
     {L"Folders", 1, BTNS_CHECK, TBSTATE_ENABLED | TBSTATE_CHECKED},
     {L"Copy", 1, 0, 0},
     {L"Back", 1, BTNS_DROPDOWN, TBSTATE_ENABLED},
     {L"Views", 1, BTNS_WHOLEDROPDOWN, TBSTATE_ENABLED}},
    {{L"Search", 0, BTNS_SHOWTEXT, TBSTATE_ENABLED},
     {L"Copy", 0, BTNS_SHOWTEXT, 0},
     {L"Folders", 0, BTNS_SHOWTEXT | BTNS_CHECK, TBSTATE_ENABLED | TBSTATE_CHECKED},
     {L"Views", 0, BTNS_SHOWTEXT | BTNS_WHOLEDROPDOWN, TBSTATE_ENABLED}},
    {{L"Views", 1, BTNS_SHOWTEXT | BTNS_WHOLEDROPDOWN, TBSTATE_ENABLED},
     {L"Search", 1, BTNS_SHOWTEXT, TBSTATE_ENABLED},
     {L"Folders", 1, BTNS_SHOWTEXT, TBSTATE_ENABLED}},
};
static const WCHAR *const combo_items[] = {L"Hello", L"World", L"Notepad", L"Calculator"};
static const WCHAR *const list_sizes[] = {L"1 KB", L"24 KB", L"66 KB", L"112 KB"};
/* A tree's items: their depth, and whether they're expanded. A disabled one has the first
 * alone, with a collapsed child. */
static const struct {
    const WCHAR *name;
    int depth, expanded;
} tree_nodes[] = {{L"Desktop", 0, 1},  {L"My Documents", 1, 0}, {L"My Music", 2, 0},
                  {L"My Computer", 1, 1}, {L"Local Disk", 2, 0}, {L"Control Panel", 2, 0},
                  {L"Recycle Bin", 1, 0}, {L"Network", 0, 0}};
static const WCHAR *const tab_names[] = {L"General", L"Advanced", L"Options"};

static INT_PTR CALLBACK page_proc(HWND w, UINT msg, WPARAM wp, LPARAM lp) {
    (void)w, (void)msg, (void)wp, (void)lp;
    return FALSE;
}

/* A property sheet's page on tab control TAB: an empty child dialog on its display area,
 * drawn with the tab's texture. */
static void tab_page(HWND tab, HWND parent) {
    static const struct {
        DLGTEMPLATE t;
        WORD menu, cls, title;
    } tmpl = {{WS_CHILD | WS_VISIBLE | DS_CONTROL, 0, 0, 0, 0, 0, 0}, 0, 0, 0};
    RECT rc;
    HWND page = CreateDialogIndirectParamW(GetModuleHandleW(NULL), &tmpl.t, parent, page_proc, 0);
    GetClientRect(tab, &rc);
    SendMessageW(tab, TCM_ADJUSTRECT, FALSE, (LPARAM)&rc);
    MapWindowPoints(tab, parent, (POINT *)&rc, 2);
    EnableThemeDialogTexture(page, ETDT_ENABLETAB);
    EnableWindow(page, IsWindowEnabled(tab));
    SetWindowPos(page, HWND_TOP, rc.left, rc.top, rc.right - rc.left, rc.bottom - rc.top,
                 SWP_NOACTIVATE);
}

static HWND controls_win;
static int controls_set;

static LRESULT CALLBACK controls_proc(HWND w, UINT msg, WPARAM wp, LPARAM lp) {
    if (msg == WM_DESTROY) {
        controls_win = NULL;
        PostQuitMessage(0);
        return 0;
    }
    return DefWindowProcW(w, msg, wp, lp);
}

/* Up-down control I and its edit, the edit made first and given I's rect. */
static void spin(unsigned i, HWND parent, HFONT font) {
    HINSTANCE inst = GetModuleHandleW(NULL);
    HWND edit = CreateWindowExW(WS_EX_CLIENTEDGE, WC_EDITW, NULL,
                                WS_CHILD | WS_VISIBLE | WS_TABSTOP | ES_AUTOHSCROLL, controls[i].x,
                                controls[i].y, controls[i].w, controls[i].h, parent, NULL, inst,
                                NULL);
    HWND updown;
    SendMessageW(edit, WM_SETFONT, (WPARAM)font, FALSE);
    updown = CreateWindowExW(0, UPDOWN_CLASSW, NULL,
                             WS_CHILD | WS_VISIBLE | UDS_ALIGNRIGHT | UDS_SETBUDDYINT |
                                 UDS_ARROWKEYS,
                             0, 0, 0, 0, parent, NULL, inst, NULL);
    SendMessageW(updown, UDM_SETBUDDY, (WPARAM)edit, 0);
    SendMessageW(updown, UDM_SETRANGE32, 0, 10);
    SendMessageW(updown, UDM_SETPOS32, 0, controls[i].pos);
    if (controls[i].max) {
        EnableWindow(edit, FALSE);
        EnableWindow(updown, FALSE);
    }
}

/* A trackbar's thumb and channel, in its own client area (the channel's as if horizontal). */
static void slider_rects(HWND c) {
    RECT t, ch;
    SendMessageW(c, TBM_GETTHUMBRECT, 0, (LPARAM)&t);
    SendMessageW(c, TBM_GETCHANNELRECT, 0, (LPARAM)&ch);
    say(L"slider thumb %d,%d %dx%d channel %d,%d %dx%d\n", (int)t.left, (int)t.top,
        (int)(t.right - t.left), (int)(t.bottom - t.top), (int)ch.left, (int)ch.top,
        (int)(ch.right - ch.left), (int)(ch.bottom - ch.top));
}

/* An image list of one 16x16 square, 1px smaller all round, as an icon. */
static HIMAGELIST square_icon(void) {
    HIMAGELIST list = ImageList_Create(16, 16, ILC_COLOR24 | ILC_MASK, 1, 0);
    HDC screen = GetDC(NULL), dc = CreateCompatibleDC(screen);
    HBITMAP bmp = CreateCompatibleBitmap(screen, 16, 16);
    HGDIOBJ old = SelectObject(dc, bmp);
    HBRUSH brush = CreateSolidBrush(RGB(0, 128, 128)), back = CreateSolidBrush(RGB(255, 0, 255));
    RECT all = {0, 0, 16, 16}, in = {1, 1, 15, 15};
    FillRect(dc, &all, back);
    FillRect(dc, &in, brush);
    SelectObject(dc, old);
    ImageList_AddMasked(list, bmp, RGB(255, 0, 255));
    DeleteObject(brush);
    DeleteObject(back);
    DeleteObject(bmp);
    DeleteDC(dc);
    ReleaseDC(NULL, screen);
    return list;
}

/* A 32-bit image list of the same square in seven stripes 2px wide, the last half transparent,
 * to show what a disabled icon makes of them. */
static HIMAGELIST striped_icon(void) {
    static const DWORD colors[] = {0xff000000, 0xffffffff, 0xffff0000, 0xff00ff00,
                                   0xff0000ff, 0xff008080, 0x80000000};
    HIMAGELIST list = ImageList_Create(16, 16, ILC_COLOR32 | ILC_MASK, 1, 0);
    BITMAPINFO bi;
    DWORD *px;
    HBITMAP bmp;
    int x, y;
    memset(&bi, 0, sizeof bi);
    bi.bmiHeader.biSize = sizeof bi.bmiHeader;
    bi.bmiHeader.biWidth = bi.bmiHeader.biHeight = 16;
    bi.bmiHeader.biPlanes = 1;
    bi.bmiHeader.biBitCount = 32;
    bmp = CreateDIBSection(NULL, &bi, DIB_RGB_COLORS, (void **)&px, NULL, 0);
    for (y = 1; y < 15; y++)
        for (x = 1; x < 15; x++) px[y * 16 + x] = colors[(x - 1) / 2];
    ImageList_Add(list, bmp, NULL);
    DeleteObject(bmp);
    return list;
}

static void say_item(const WCHAR *what, unsigned i, const RECT *rc) {
    say(L"%s %d %d,%d %dx%d\n", what, i, (int)rc->left, (int)rc->top, (int)(rc->right - rc->left),
        (int)(rc->bottom - rc->top));
}

/* Fill list view C as entry I says (a disabled one has only the first column), and print its headers', rows' and labels' rects, in its
 * client area. */
static void fill_list(HWND c, unsigned i) {
    static const struct {
        const WCHAR *name;
        int fmt, width;
    } columns[] = {{L"Name", LVCFMT_LEFT, 80}, {L"Size", LVCFMT_RIGHT, 60}};
    HWND header = (HWND)SendMessageW(c, LVM_GETHEADER, 0, 0);
    LVCOLUMNW col;
    LVITEMW it;
    HDITEMW hd;
    RECT rc;
    unsigned j;
    const unsigned ncolumns = controls[i].max ? 1 : 2;
    if (controls[i].page) {
        SendMessageW(c, LVM_SETIMAGELIST, LVSIL_SMALL, (LPARAM)square_icon());
        SendMessageW(c, LVM_SETEXTENDEDLISTVIEWSTYLE, LVS_EX_FULLROWSELECT, LVS_EX_FULLROWSELECT);
    }
    for (j = 0; j < ncolumns; j++) {
        memset(&col, 0, sizeof col);
        col.mask = LVCF_TEXT | LVCF_WIDTH | LVCF_FMT;
        col.fmt = columns[j].fmt;
        col.cx = columns[j].width;
        col.pszText = (WCHAR *)columns[j].name;
        SendMessageW(c, LVM_INSERTCOLUMNW, j, (LPARAM)&col);
    }
    /* Sorted by name, ascending; with icons, by size, descending. */
    memset(&hd, 0, sizeof hd);
    hd.mask = HDI_FORMAT;
    hd.fmt = HDF_STRING | (controls[i].page ? HDF_RIGHT | HDF_SORTDOWN : HDF_LEFT | HDF_SORTUP);
    SendMessageW(header, HDM_SETITEMW, controls[i].page ? 1 : 0, (LPARAM)&hd);
    for (j = 0; j < sizeof combo_items / sizeof *combo_items; j++) {
        if (!controls[i].page && j == 3) break;
        memset(&it, 0, sizeof it);
        it.mask = LVIF_TEXT | LVIF_IMAGE;
        it.iItem = j;
        it.pszText = (WCHAR *)combo_items[j];
        SendMessageW(c, LVM_INSERTITEMW, 0, (LPARAM)&it);
        it.mask = LVIF_TEXT;
        it.iSubItem = 1;
        it.pszText = (WCHAR *)list_sizes[j];
        SendMessageW(c, LVM_SETITEMW, 0, (LPARAM)&it);
    }
    memset(&it, 0, sizeof it);
    it.stateMask = it.state = LVIS_SELECTED | LVIS_FOCUSED;
    SendMessageW(c, LVM_SETITEMSTATE, controls[i].pos, (LPARAM)&it);
    for (j = 0; j < ncolumns; j++) {
        SendMessageW(header, HDM_GETITEMRECT, j, (LPARAM)&rc);
        say_item(L"header", j, &rc);
    }
    for (j = 0; j < 2; j++) {
        rc.left = LVIR_BOUNDS;
        SendMessageW(c, LVM_GETITEMRECT, j, (LPARAM)&rc);
        say_item(L"row", j, &rc);
        rc.left = LVIR_LABEL;
        SendMessageW(c, LVM_GETITEMRECT, j, (LPARAM)&rc);
        say_item(L"label", j, &rc);
    }
}

/* Fill tree view C as entry I says, and print its items' rows and labels, in its client area. */
static void fill_tree(HWND c, unsigned i) {
    enum { NODES = sizeof tree_nodes / sizeof *tree_nodes };
    HTREEITEM items[NODES], parents[3] = {TVI_ROOT, TVI_ROOT, TVI_ROOT};
    TVINSERTSTRUCTW in;
    RECT rc;
    int j;
    const int nodes = controls[i].max ? 2 : NODES;
    if (controls[i].page) SendMessageW(c, TVM_SETIMAGELIST, TVSIL_NORMAL, (LPARAM)square_icon());
    for (j = 0; j < nodes; j++) {
        memset(&in, 0, sizeof in);
        in.hParent = tree_nodes[j].depth ? parents[tree_nodes[j].depth - 1] : TVI_ROOT;
        in.hInsertAfter = TVI_LAST;
        in.item.mask = TVIF_TEXT;
        in.item.pszText = (WCHAR *)tree_nodes[j].name;
        items[j] = (HTREEITEM)SendMessageW(c, TVM_INSERTITEMW, 0, (LPARAM)&in);
        parents[tree_nodes[j].depth] = items[j];
    }
    for (j = 0; j < nodes; j++)
        if (tree_nodes[j].expanded && !controls[i].max)
            SendMessageW(c, TVM_EXPAND, TVE_EXPAND, (LPARAM)items[j]);
    SendMessageW(c, TVM_SELECTITEM, TVGN_CARET, (LPARAM)items[controls[i].pos]);
    say(L"tree indent %d item height %d\n", (int)SendMessageW(c, TVM_GETINDENT, 0, 0),
        (int)SendMessageW(c, TVM_GETITEMHEIGHT, 0, 0));
    for (j = 0; j < nodes; j++) {
        memcpy(&rc, &items[j], sizeof items[j]);
        if (!SendMessageW(c, TVM_GETITEMRECT, TRUE, (LPARAM)&rc)) continue;
        say_item(L"label", j, &rc);
    }
}

/* Fill tool bar C as entry I says, print its buttons' rects in its client area, and put it in
 * REBAR, if any, printing the band's rect and its toolbar's place in it. */
static void fill_toolbar(HWND c, unsigned i, HWND rebar) {
    const int row = controls[i].page;
    REBARBANDINFOW band;
    TBBUTTON b;
    RECT rc;
    SIZE size;
    int j, n;
    SendMessageW(c, TB_BUTTONSTRUCTSIZE, sizeof b, 0);
    SendMessageW(c, TB_SETEXTENDEDSTYLE, 0,
                 TBSTYLE_EX_DRAWDDARROWS | TBSTYLE_EX_HIDECLIPPEDBUTTONS |
                     (controls[i].style & TBSTYLE_LIST ? TBSTYLE_EX_MIXEDBUTTONS : 0));
    SendMessageW(c, TB_SETIMAGELIST, 0, (LPARAM)striped_icon());
    for (j = 0; tool_buttons[row][j].text; j++) {
        const BOOL sep = tool_buttons[row][j].style & BTNS_SEP;
        memset(&b, 0, sizeof b);
        b.iBitmap = sep ? 0 : tool_buttons[row][j].icon ? 0 : I_IMAGENONE;
        b.idCommand = sep ? 0 : 100 + j;
        b.fsState = tool_buttons[row][j].state;
        b.fsStyle = tool_buttons[row][j].style | (sep ? 0 : BTNS_AUTOSIZE);
        b.iString = sep ? 0 : (INT_PTR)tool_buttons[row][j].text;
        SendMessageW(c, TB_ADDBUTTONSW, 1, (LPARAM)&b);
    }
    n = j;
    SendMessageW(c, TB_AUTOSIZE, 0, 0);
    SendMessageW(c, TB_GETMAXSIZE, 0, (LPARAM)&size);
    say(L"toolbar %d size %dx%d padding %d,%d\n", row, (int)size.cx, (int)size.cy,
        LOWORD(SendMessageW(c, TB_GETPADDING, 0, 0)), HIWORD(SendMessageW(c, TB_GETPADDING, 0, 0)));
    for (j = 0; j < n; j++) {
        SendMessageW(c, TB_GETITEMRECT, j, (LPARAM)&rc);
        say_item(L"button", j, &rc);
    }
    if (!rebar) return;
    memset(&band, 0, sizeof band);
    band.cbSize = REBARBANDINFOW_V6_SIZE;
    band.fMask = RBBIM_STYLE | RBBIM_CHILD | RBBIM_CHILDSIZE | RBBIM_SIZE | RBBIM_IDEALSIZE;
    band.fStyle = RBBS_GRIPPERALWAYS | RBBS_USECHEVRON | (controls[i].pos == 1 ? RBBS_BREAK : 0);
    band.hwndChild = c;
    band.cyMinChild = size.cy;
    band.cx = controls[i].max;
    band.cxIdeal = size.cx;
    n = (int)SendMessageW(rebar, RB_GETBANDCOUNT, 0, 0);
    SendMessageW(rebar, RB_INSERTBANDW, (WPARAM)-1, (LPARAM)&band);
    SendMessageW(rebar, RB_GETRECT, n, (LPARAM)&rc);
    say_item(L"band", n, &rc);
    SendMessageW(rebar, RB_GETBANDBORDERS, n, (LPARAM)&rc);
    say(L"band %d borders %d,%d,%d,%d\n", n, (int)rc.left, (int)rc.top, (int)rc.right,
        (int)rc.bottom);
}

static DWORD WINAPI controls_thread(LPVOID ready) {
    INITCOMMONCONTROLSEX icc = {sizeof icc, ICC_PROGRESS_CLASS | ICC_STANDARD_CLASSES |
                                                     ICC_TAB_CLASSES | ICC_UPDOWN_CLASS |
                                                     ICC_BAR_CLASSES | ICC_LISTVIEW_CLASSES |
                                                     ICC_TREEVIEW_CLASSES | ICC_COOL_CLASSES};
    WNDCLASSW wc = {0};
    RECT r = {0, 0, 330, 175};
    DWORD style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU;
    HFONT font = CreateFontW(-11, 0, 0, 0, FW_NORMAL, 0, 0, 0, DEFAULT_CHARSET, 0, 0, 0, 0,
                             L"Tahoma");
    HWND focus = NULL, rebar = NULL;
    MSG m;
    unsigned i, j;
    InitCommonControlsEx(&icc);
    wc.lpfnWndProc = controls_proc;
    wc.hInstance = GetModuleHandleW(NULL);
    wc.hCursor = LoadCursorW(NULL, (LPCWSTR)IDC_ARROW);
    wc.hbrBackground = (HBRUSH)(COLOR_BTNFACE + 1);
    wc.lpszClassName = L"XpProbeControls";
    RegisterClassW(&wc);
    AdjustWindowRectEx(&r, style, FALSE, 0);
    controls_win = CreateWindowExW(0, wc.lpszClassName, L"Controls", style, 100, 100,
                                   r.right - r.left, r.bottom - r.top, NULL, NULL,
                                   wc.hInstance, NULL);
    for (i = 0; i < sizeof controls / sizeof *controls; i++) {
        HWND c;
        /* Lists and trees have an edit's border. */
        const BOOL view = controls[i].set == SET_LIST || controls[i].set == SET_TREE;
        const BOOL bar = !lstrcmpW(controls[i].cls, TOOLBARCLASSNAMEW);
        const BOOL cool = !lstrcmpW(controls[i].cls, REBARCLASSNAMEW);
        if (controls[i].set != controls_set) continue;
        if (!lstrcmpW(controls[i].cls, UPDOWN_CLASSW)) {
            spin(i, controls_win, font);
            continue;
        }
        c = CreateWindowExW(view ? WS_EX_CLIENTEDGE : 0, controls[i].cls, NULL,
                            WS_CHILD | WS_VISIBLE | (bar || cool ? 0 : WS_TABSTOP) |
                                (bar ? TBSTYLE_FLAT | TBSTYLE_TRANSPARENT | TBSTYLE_TOOLTIPS : 0) |
                                (bar || cool ? CCS_NORESIZE | CCS_NOPARENTALIGN | CCS_NODIVIDER |
                                                   WS_CLIPSIBLINGS | WS_CLIPCHILDREN
                                             : 0) |
                                controls[i].style,
                            controls[i].x, controls[i].y, controls[i].w, controls[i].h,
                            bar && controls[i].pos ? rebar : controls_win, NULL, wc.hInstance,
                            NULL);
        if (cool) {
            rebar = c;
        } else if (bar) {
            SendMessageW(c, WM_SETFONT, (WPARAM)font, FALSE);
            fill_toolbar(c, i, controls[i].pos ? rebar : NULL);
        } else if (!lstrcmpW(controls[i].cls, WC_COMBOBOXW)) {
            SendMessageW(c, WM_SETFONT, (WPARAM)font, FALSE);
            for (j = 0; j < sizeof combo_items / sizeof *combo_items; j++)
                SendMessageW(c, CB_ADDSTRING, 0, (LPARAM)combo_items[j]);
            SendMessageW(c, CB_SETCURSEL, controls[i].pos, 0);
            if (controls[i].max) EnableWindow(c, FALSE);
            else focus = c;
        } else if (!lstrcmpW(controls[i].cls, WC_TABCONTROLW)) {
            TCITEMW it;
            memset(&it, 0, sizeof it);
            it.mask = TCIF_TEXT;
            SendMessageW(c, WM_SETFONT, (WPARAM)font, FALSE);
            for (j = 0; j < (unsigned)controls[i].page; j++) {
                it.pszText = (WCHAR *)tab_names[j];
                SendMessageW(c, TCM_INSERTITEMW, j, (LPARAM)&it);
            }
            SendMessageW(c, TCM_SETCURSEL, controls[i].pos, 0);
            if (controls[i].max) EnableWindow(c, FALSE);
            tab_page(c, controls_win);
        } else if (!lstrcmpW(controls[i].cls, TRACKBAR_CLASSW)) {
            SendMessageW(c, TBM_SETRANGE, FALSE, MAKELPARAM(0, 10));
            if (!(controls[i].style & TBS_NOTICKS))
                SendMessageW(c, TBM_SETTICFREQ, controls[i].page, 0);
            SendMessageW(c, TBM_SETPOS, TRUE, controls[i].pos);
            if (controls[i].max) EnableWindow(c, FALSE);
            slider_rects(c);
        } else if (view) {
            SendMessageW(c, WM_SETFONT, (WPARAM)font, FALSE);
            if (!lstrcmpW(controls[i].cls, WC_LISTVIEWW)) {
                fill_list(c, i);
            } else if (!lstrcmpW(controls[i].cls, WC_TREEVIEWW)) {
                fill_tree(c, i);
            } else {
                for (j = 0; j < sizeof combo_items / sizeof *combo_items; j++)
                    SendMessageW(c, LB_ADDSTRING, 0, (LPARAM)combo_items[j]);
                SendMessageW(c, LB_SETCURSEL, controls[i].pos, 0);
            }
            if (controls[i].max) EnableWindow(c, FALSE);
            if (controls[i].page == 2) focus = c;
        } else if (!controls[i].page) {
            SendMessageW(c, PBM_SETRANGE32, 0, 100);
            SendMessageW(c, PBM_SETPOS, controls[i].pos, 0);
        } else {
            SCROLLINFO si = {sizeof si, SIF_ALL | SIF_DISABLENOSCROLL, 0, controls[i].max,
                             controls[i].page, controls[i].pos, 0};
            SetScrollInfo(c, SB_CTL, &si, FALSE);
            /* A control isn't disabled by SIF_DISABLENOSCROLL, as a window's scroll bar is. */
            if (controls[i].page > controls[i].max) EnableScrollBar(c, SB_CTL, ESB_DISABLE_BOTH);
        }
    }
    ShowWindow(controls_win, SW_SHOW);
    if (focus) SetFocus(focus);
    SetEvent(ready);
    while (GetMessageW(&m, NULL, 0, 0) > 0) {
        TranslateMessage(&m);
        DispatchMessageW(&m);
    }
    DeleteObject(font);
    return 0;
}

static void cmd_controls(int argc, WCHAR **argv) {
    int set = SET_BARS, arg = 1;
    if (argc > arg) {
        for (set = 0; set < SET_COUNT && lstrcmpW(argv[arg], control_sets[set]); set++) {}
        if (set < SET_COUNT) arg++;
        else set = SET_BARS;
    }
    if (argc > arg && !lstrcmpW(argv[arg], L"close")) {
        if (controls_win) PostMessageW(controls_win, WM_CLOSE, 0, 0);
        return;
    }
    if (controls_win && controls_set != set) {
        say(L"error: another set is open: close it first\n");
        return;
    }
    if (!controls_win) {
        HANDLE ready = CreateEventW(NULL, TRUE, FALSE, NULL);
        controls_set = set;
        CloseHandle(CreateThread(NULL, 0, controls_thread, ready, 0, NULL));
        WaitForSingleObject(ready, 5000);
        CloseHandle(ready);
    }
    if (controls_win) {
        tree_depth = 0;
        tree(controls_win);
    } else {
        say(L"error: no window\n");
    }
}


/* --- Main loop --- */

/* Split a line into words; "quoted words" may hold spaces. rest[i] is the line as sent from
 * word i on, for commands whose last argument is free text. */
static void run(WCHAR *line) {
    static WCHAR copy[1024];
    WCHAR *argv[16], *rest[16];
    int argc = 0;
    WCHAR *p = line;
    lstrcpynW(copy, line, 1024);
    while (*p && argc < 16) {
        while (*p == L' ') *p++ = 0;
        if (!*p) break;
        rest[argc] = copy + (p - line);
        if (*p == L'"') {
            argv[argc++] = ++p;
            while (*p && *p != L'"') p++;
            if (*p) *p++ = 0;
        } else {
            argv[argc++] = p;
            while (*p && *p != L' ') p++;
        }
    }
    if (!argc) return;
    if (!lstrcmpW(argv[0], L"ping"))
        say(L"xpprobe %d theme-active=%d\n", VERSION, IsThemeActive());
    else if (!lstrcmpW(argv[0], L"windows")) cmd_windows(argc, argv);
    else if (!lstrcmpW(argv[0], L"at")) cmd_at(argc, argv);
    else if (!lstrcmpW(argv[0], L"metrics")) cmd_metrics();
    else if (!lstrcmpW(argv[0], L"params")) cmd_params();
    else if (!lstrcmpW(argv[0], L"smoothing")) cmd_smoothing(argc, argv);
    else if (!lstrcmpW(argv[0], L"colors")) cmd_colors();
    else if (!lstrcmpW(argv[0], L"keys")) cmd_keys(argc, argv);
    else if (!lstrcmpW(argv[0], L"locale")) cmd_locale(argc, argv);
    else if (!lstrcmpW(argv[0], L"theme")) cmd_theme(argc, argv);
    else if (!lstrcmpW(argv[0], L"text") || !lstrcmpW(argv[0], L"pixels"))
        cmd_text(argc, argv, rest);
    else if (!lstrcmpW(argv[0], L"items")) cmd_items(argc, argv);
    else if (!lstrcmpW(argv[0], L"controls")) cmd_controls(argc, argv);
    else if (!lstrcmpW(argv[0], L"foreground")) cmd_foreground(argc, argv);
    else if (!lstrcmpW(argv[0], L"move")) cmd_move(argc, argv);
    else if (!lstrcmpW(argv[0], L"recent")) cmd_recent(argc, argv);
    else if (!lstrcmpW(argv[0], L"mail")) cmd_mail(argc, argv);
    else if (!lstrcmpW(argv[0], L"message")) cmd_message(argc, argv, rest);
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
    /* The screen saver would hide the desktop from our queries, and from autorun, which
     * restarts us: turn it off until logoff, without saving that in the user's settings. */
    SystemParametersInfoW(SPI_SETSCREENSAVEACTIVE, FALSE, NULL, 0);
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
