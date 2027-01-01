// The "winxp" platform theme: what Qt asks the desktop for, answered as XP's does. Fonts and
// colours are XP's own (dev/vm/xp.sh probe params, colors); the rest of Qt's generic Unix theme
// (the D-Bus tray and menu bar, icons, cursors) is kept.
#include <QtGui/private/qgenericunixtheme_p.h>
#include <QtGui/qpa/qplatformthemeplugin.h>

#include <QtGui/private/qfont_p.h>
#include <QtGui/qpa/qwindowsysteminterface.h>

#include <QDir>
#include <QFileInfo>
#include <QFileSystemWatcher>
#include <QFont>
#include <QGuiApplication>
#include <QPalette>
#include <QWindow>

#include <fontconfig/fontconfig.h>

namespace {

// XP's fonts are given in pixels (lfMessageFont: Tahoma, -11). Qt on Wayland counts 96 dots
// to the inch, so 8.25pt is 11px exactly; a pixel size would leave programs no point size.
QFont xpFont(const char *family, double points, QFont::Weight weight = QFont::Normal)
{
    QFont font(QString::fromLatin1(family));
    font.setPointSizeF(points);
    font.setWeight(weight);
    // GDI's text calls don't kern (session/winxp-session turns it off for fontconfig).
    font.setKerning(false);
    return font;
}

// XP's system colours (COLOR_*), Luna Blue's. A themed control's own colours, such as a
// button's disabled text, are the style's.
QPalette xpPalette()
{
    const QColor face(0xec, 0xe9, 0xd8);        // COLOR_BTNFACE
    const QColor shadow(0xac, 0xa8, 0x99);      // COLOR_BTNSHADOW, COLOR_GRAYTEXT
    const QColor darkShadow(0x71, 0x6f, 0x64);  // COLOR_3DDKSHADOW
    const QColor light(0xf1, 0xef, 0xe2);       // COLOR_3DLIGHT
    const QColor white(0xff, 0xff, 0xff);       // COLOR_WINDOW, COLOR_BTNHIGHLIGHT
    const QColor black(0x00, 0x00, 0x00);       // COLOR_WINDOWTEXT, COLOR_BTNTEXT
    const QColor highlight(0x31, 0x6a, 0xc5);   // COLOR_HIGHLIGHT

    QPalette p;
    for (auto group : {QPalette::Active, QPalette::Inactive, QPalette::Disabled}) {
        p.setColor(group, QPalette::Window, face);
        p.setColor(group, QPalette::Button, face);
        p.setColor(group, QPalette::Base, white);
        p.setColor(group, QPalette::AlternateBase, light);
        p.setColor(group, QPalette::WindowText, black);
        p.setColor(group, QPalette::ButtonText, black);
        p.setColor(group, QPalette::Text, black);
        p.setColor(group, QPalette::Light, white);
        p.setColor(group, QPalette::Midlight, light);
        p.setColor(group, QPalette::Mid, shadow);
        p.setColor(group, QPalette::Dark, shadow);
        p.setColor(group, QPalette::Shadow, darkShadow);
        p.setColor(group, QPalette::Highlight, highlight);
        p.setColor(group, QPalette::HighlightedText, white);
        p.setColor(group, QPalette::BrightText, white);
        p.setColor(group, QPalette::ToolTipBase, QColor(0xff, 0xff, 0xe1));  // COLOR_INFOBK
        p.setColor(group, QPalette::ToolTipText, black);                      // COLOR_INFOTEXT
        p.setColor(group, QPalette::PlaceholderText, shadow);
        p.setColor(group, QPalette::Link, QColor(0x00, 0x00, 0xff));
        p.setColor(group, QPalette::LinkVisited, QColor(0x80, 0x00, 0x80));
        p.setColor(group, QPalette::Accent, highlight);
    }
    for (auto role : {QPalette::WindowText, QPalette::Text, QPalette::ButtonText})
        p.setColor(QPalette::Disabled, role, shadow);
    // Disabled edits, lists and trees are the dialog's colour.
    p.setColor(QPalette::Disabled, QPalette::Base, face);
    return p;
}

// The shell's fontconfig file, which says how to smooth fonts (shell/src/font_smoothing.rs).
QString fontsConf()
{
    QString state = qEnvironmentVariable("XDG_STATE_HOME");
    if (!QDir::isAbsolutePath(state))
        state = QDir::homePath() + QLatin1String("/.local/state");
    return state + QLatin1String("/winxp-wayland/fonts.conf");
}

class WinXPTheme : public QGenericUnixTheme
{
public:
    WinXPTheme()
        : m_message(xpFont("Tahoma", 8.25)),
          // Notepad's default font: Lucida Console, 10pt.
          m_fixed(xpFont("Lucida Console", 10)),
          m_title(xpFont("Trebuchet MS", 9.75, QFont::Bold)),
          m_dockTitle(xpFont("Tahoma", 8.25, QFont::Bold)),
          m_palette(xpPalette())
    {
        // The folder: the shell replaces the file, which ends a watch on it.
        const QFileInfo conf(fontsConf());
        m_fontsChanged = conf.lastModified();
        // Once the program has its event dispatcher, which comes after its theme.
        QMetaObject::invokeMethod(
            &m_later,
            [this, folder = conf.path()] {
                auto watcher = new QFileSystemWatcher({folder}, &m_later);
                QObject::connect(watcher, &QFileSystemWatcher::directoryChanged, watcher,
                                 [this] { readFonts(); });
            },
            Qt::QueuedConnection);
    }

    const QPalette *palette(Palette type) const override
    {
        return type == SystemPalette ? &m_palette : nullptr;
    }

    const QFont *font(Font type) const override
    {
        switch (type) {
        case FixedFont:
        case EditorFont:
            return &m_fixed;
        case TitleBarFont:
        case MdiSubWindowTitleFont:
            return &m_title;  // lfCaptionFont: Trebuchet MS, -13, bold
        case DockWidgetTitleFont:
            return &m_dockTitle;  // lfSmCaptionFont: Tahoma, -11, bold
        default:
            return &m_message;  // lfMessageFont, lfMenuFont, lfStatusFont: Tahoma, -11
        }
    }

    Qt::ColorScheme colorScheme() const override { return Qt::ColorScheme::Light; }

    QVariant themeHint(ThemeHint hint) const override
    {
        switch (hint) {
        case StyleNames:
            return QStringList{QStringLiteral("winxp")};
        case SystemIconThemeName:
            return QStringLiteral("winxp");
        case SystemIconFallbackThemeName:
            return QStringLiteral("hicolor");
        case KeyboardScheme:
            return int(WindowsKeyboardScheme);
        case DialogButtonBoxLayout:
            return 0;  // QDialogButtonBox::WinLayout: OK, then Cancel, on the right
        case DialogButtonBoxButtonsHaveIcons:
        case ShowIconsInMenus:
        case ItemViewActivateItemOnSingleClick:
        case MenuSelectionWraps:
            return false;
        case ContextMenuOnMouseRelease:
        case ShowShortcutsInContextMenus:
        case MenuBarFocusOnAltPressRelease:
        case UseFullScreenForPopupMenu:
            return true;
        case ToolButtonStyle:
            return int(Qt::ToolButtonIconOnly);
        case TabFocusBehavior:
            return int(Qt::TabFocusAllControls);
        case MouseDoubleClickInterval:
            return 500;  // GetDoubleClickTime
        case MouseDoubleClickDistance:
            return 4;  // SM_CXDOUBLECLK
        case StartDragDistance:
            return 4;  // SM_CXDRAG
        case CursorFlashTime:
            return 1060;  // GetCaretBlinkTime is 530, half of Qt's cycle
        case KeyboardInputInterval:
            return 1000;
        case PasswordMaskCharacter:
            return QChar(0x25cf);
        case WheelScrollLines:
            return 3;  // SPI_GETWHEELSCROLLLINES
        default:
            return QGenericUnixTheme::themeHint(hint);
        }
    }

private:
    // Fonts are smoothed another way: have fontconfig read its files anew, and every font looked
    // up and every window drawn again.
    void readFonts()
    {
        const QDateTime changed = QFileInfo(fontsConf()).lastModified();
        if (changed == m_fontsChanged)
            return;
        m_fontsChanged = changed;
        FcInitReinitialize();
        // Not clear(): that misses what fonts have kept from before an earlier one.
        QFontCache::cleanup();
        QWindowSystemInterface::handleThemeChange();
    }

    QObject m_later;
    QDateTime m_fontsChanged;
    QFont m_message, m_fixed, m_title, m_dockTitle;
    QPalette m_palette;
};

}  // namespace

class WinXPThemePlugin : public QPlatformThemePlugin
{
    Q_OBJECT
    Q_PLUGIN_METADATA(IID QPlatformThemeFactoryInterface_iid FILE "theme.json")

public:
    QPlatformTheme *create(const QString &key, const QStringList &) override
    {
        return key.compare(QLatin1String("winxp"), Qt::CaseInsensitive) == 0 ? new WinXPTheme
                                                                               : nullptr;
    }
};

#include "theme.moc"
