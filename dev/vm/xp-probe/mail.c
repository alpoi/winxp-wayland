/* xpmail.dll: a mail program for sendmail.dll (Send To's Mail Recipient), which hands it each
 * message through MAPISendMail. It only writes to C:\xpmail.log what it was given: the subject,
 * the text and, for each file attached, its name, size, picture size and, of a JPEG, the first
 * numbers of its first quantization table, which tell its quality. `probe mail` turns it on.
 * Copyright (C) 2026 winxp-wayland contributors. GPL-3.0-or-later.
 */
#define WIN32_LEAN_AND_MEAN
#include <stdarg.h>
#include <windows.h>
#include <mapi.h>

static HANDLE out;

static void say(const char *fmt, ...) {
    static char buf[1100];
    va_list ap;
    DWORD n;
    va_start(ap, fmt);
    wvsprintfA(buf, fmt, ap);
    va_end(ap);
    WriteFile(out, buf, lstrlenA(buf), &n, NULL);
}

static int big(const BYTE *p) { return p[0] << 8 | p[1]; }

static void picture(const BYTE *d, DWORD n) {
    DWORD i = 2;
    int k, tables = 0;
    if (n > 26 && d[0] == 'B' && d[1] == 'M')
        say(" bmp %dx%d", *(const int *)(d + 18), *(const int *)(d + 22));
    else if (n > 24 && d[0] == 0x89 && d[1] == 'P')
        say(" png %dx%d", big(d + 18), big(d + 22));
    else if (n > 10 && d[0] == 'G' && d[1] == 'I')
        say(" gif %dx%d", d[6] | d[7] << 8, d[8] | d[9] << 8);
    if (n < 4 || d[0] != 0xff || d[1] != 0xd8) return;
    say(" jpeg");
    while (i + 21 < n && d[i] == 0xff && d[i + 1] != 0xda) {
        int marker = d[i + 1];
        if (marker >= 0xc0 && marker <= 0xc2)
            say(" %dx%d sampling 0x%02x", big(d + i + 7), big(d + i + 5), d[i + 11]);
        if (marker == 0xdb && !tables++) {
            say(" table");
            for (k = 0; k < 16; k++) say(" %d", d[i + 5 + k]);
        }
        if (marker == 0xe1) say(" exif");
        i += 2 + big(d + i + 2);
    }
}

__declspec(dllexport) ULONG WINAPI MAPISendMail(LHANDLE session, ULONG_PTR parent,
                                                lpMapiMessage m, FLAGS flags, ULONG reserved) {
    ULONG i;
    (void)session, (void)parent, (void)reserved;
    out = CreateFileA("C:\\xpmail.log", GENERIC_WRITE, FILE_SHARE_READ, NULL, OPEN_ALWAYS, 0, NULL);
    if (out == INVALID_HANDLE_VALUE) return MAPI_E_FAILURE;
    SetFilePointer(out, 0, NULL, FILE_END);
    say("message flags 0x%x files %d\nsubject \"%s\"\ntext \"%s\"\n", flags, m->nFileCount,
        m->lpszSubject ? m->lpszSubject : "", m->lpszNoteText ? m->lpszNoteText : "");
    for (i = 0; i < m->nFileCount; i++) {
        MapiFileDesc *f = &m->lpFiles[i];
        HANDLE h = CreateFileA(f->lpszPathName, GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE,
                               NULL, OPEN_EXISTING, 0, NULL);
        say("file \"%s\" at %s", f->lpszFileName ? f->lpszFileName : "", f->lpszPathName);
        if (h != INVALID_HANDLE_VALUE) {
            DWORD n = GetFileSize(h, NULL), got = 0;
            BYTE *d = HeapAlloc(GetProcessHeap(), HEAP_ZERO_MEMORY, n + 1);
            say(" %d bytes", n);
            if (d && ReadFile(h, d, n, &got, NULL)) picture(d, got);
            if (d) HeapFree(GetProcessHeap(), 0, d);
            CloseHandle(h);
        }
        say("\n");
    }
    CloseHandle(out);
    return SUCCESS_SUCCESS;
}

BOOL WINAPI entry(HINSTANCE self, DWORD why, LPVOID unused) {
    (void)self, (void)why, (void)unused;
    return TRUE;
}
