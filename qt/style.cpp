// The "winxp" style: Qt's Windows style, whose metrics are classic Windows', with Luna's controls
// drawn from luna.msstyles' bitmaps (luna.h) as XP's uxtheme draws them. Each part names its
// luna.msstyles section; its numbers are measured against XP (tools/scenes/qt-*). Without the
// assets a part falls back to the Windows style's.
#include "luna.h"

#include <QAbstractButton>
#include <QAbstractItemView>
#include <QAbstractSpinBox>
#include <QApplication>
#include <QComboBox>
#include <QFrame>
#include <QGroupBox>
#include <QHeaderView>
#include <QLineEdit>
#include <QListView>
#include <QMainWindow>
#include <QMenu>
#include <QMenuBar>
#include <QPainter>
#include <QProxyStyle>
#include <QScrollBar>
#include <QSlider>
#include <QStyleFactory>
#include <QStyleOption>
#include <QStylePlugin>
#include <QTabBar>
#include <QTabWidget>
#include <QToolBar>
#include <QToolButton>
#include <QTreeView>

#include <tuple>
#include <utility>

namespace {

// Luna's text colour for a disabled button, check box or radio ([Button.*] TextColor).
const QColor buttonDisabledText(0xa1, 0xa1, 0x92);
// [Button.GroupBox] TextColor.
const QRgb groupBoxText = 0xff0046d5;
// [Edit] BorderColor: a bordered edit's 1px outline, inside which XP fills the background.
const QColor editBorder(0x7f, 0x9d, 0xb9);
// [Combobox] BorderColor and FillColor, disabled: the outline, and a ring inside it.
const QColor comboDisabledBorder(0xc9, 0xc7, 0xba);
const QColor comboDisabledFill(0xf5, 0xf4, 0xea);

// [TrackBar.Tics] Color.
const QColor sliderTick(0xa1, 0xa1, 0x92);

// [Rebar.Band] EdgeShadowColor: the line between tool bars, a white one after it.
const QColor bandEdge(0xd8, 0xd2, 0xbd);

// Widgets with hot states, which need hover events.
bool hasHotState(const QWidget *widget)
{
    return qobject_cast<const QAbstractButton *>(widget) ||
           qobject_cast<const QComboBox *>(widget) || qobject_cast<const QScrollBar *>(widget) ||
           qobject_cast<const QTabBar *>(widget) || qobject_cast<const QHeaderView *>(widget) ||
           qobject_cast<const QAbstractSpinBox *>(widget) || qobject_cast<const QSlider *>(widget);
}

// A frame of a part's bitmap for the option's state, in luna.msstyles' order: normal, hot,
// pressed, disabled.
int stateIndex(const QStyleOption *option)
{
    if (!(option->state & QStyle::State_Enabled))
        return 3;
    if (option->state & QStyle::State_Sunken)
        return 2;
    if (option->state & QStyle::State_MouseOver)
        return 1;
    return 0;
}

// XP's menu shadow (SPI_GETDROPSHADOW), measured over white: a 5px band along the right and
// bottom edges, starting 5px along each, as the alpha of black. kShadowEdge is a column of the
// right band (a row of the bottom one) going outwards; kShadowStart its first 5 rows, fading in
// (transposed, the bottom band's first 5 columns); kShadowCorner the square past both.
constexpr int ShadowSize = 5;
constexpr int kShadowEdge[ShadowSize] = {113, 84, 43, 14, 3};
constexpr int kShadowStart[ShadowSize][ShadowSize] = {
    {13, 9, 5, 2, 1}, {38, 28, 14, 5, 1}, {75, 56, 28, 10, 2},
    {100, 75, 38, 13, 2}, {111, 83, 42, 14, 3}};
constexpr int kShadowCorner[ShadowSize][ShadowSize] = {
    {100, 75, 38, 13, 2}, {75, 56, 28, 10, 2}, {38, 28, 14, 5, 1},
    {13, 9, 5, 2, 1}, {2, 2, 1, 1, 0}};

// Win32's MulDiv for non-negative numbers: a * b / c, rounded to nearest.
int mulDiv(qint64 a, qint64 b, qint64 c)
{
    return c > 0 ? int((a * b + c / 2) / c) : 0;
}

class WinXPStyle : public QProxyStyle
{
    Q_OBJECT

public:
    WinXPStyle() : QProxyStyle(QStyleFactory::create(QStringLiteral("windows"))) {}

    // DrawText centres text in whole pixels, an odd one left over going below it, where Qt puts
    // the text half a pixel down, and so the odd one above.
    void drawItemText(QPainter *painter, const QRect &rect, int flags, const QPalette &palette,
                      bool enabled, const QString &text, QPalette::ColorRole role) const override
    {
        QRect box = rect;
        if (flags & Qt::AlignVCenter) {
            // Measured at the top: centred, its half pixels would be rounded out.
            const int top = flags & ~Qt::AlignVCenter;
            const int spare =
                rect.height() - painter->fontMetrics().boundingRect(rect, top, text).height();
            if (spare > 0 && spare % 2)
                box.setHeight(rect.height() - 1);
        }
        QProxyStyle::drawItemText(painter, box, flags, palette, enabled, text, role);
    }

    // The platform theme says that fonts are smoothed another way (theme.cpp), which changes
    // nothing Qt draws windows again for.
    void polish(QApplication *app) override
    {
        QProxyStyle::polish(app);
        app->installEventFilter(this);
    }

    bool eventFilter(QObject *object, QEvent *event) override
    {
        if (object == qApp && event->type() == QEvent::ThemeChange) {
            for (QWidget *widget : QApplication::allWidgets())
                widget->update();
        }
        return QProxyStyle::eventFilter(object, event);
    }

    void polish(QWidget *widget) override
    {
        QProxyStyle::polish(widget);
        if (hasHotState(widget))
            widget->setAttribute(Qt::WA_Hover);
        // A menu draws its own shadow, beyond its right and bottom edges.
        if (auto menu = qobject_cast<QMenu *>(widget)) {
            menu->setAttribute(Qt::WA_TranslucentBackground);
            menu->setContentsMargins(0, 0, ShadowSize, ShadowSize);
        }
        // So does a tooltip.
        if (isTip(widget)) {
            widget->setAttribute(Qt::WA_TranslucentBackground);
            widget->setContentsMargins(0, 0, ShadowSize, ShadowSize);
        }
        // A click on a tab focuses the tab bar, as a tab control.
        if (auto bar = qobject_cast<QTabBar *>(widget))
            bar->setFocusPolicy(Qt::StrongFocus);
        // A row's focus rectangle goes all along it (viewItem draws it), so all of it is to be
        // redrawn when the current item moves.
        if (auto tree = qobject_cast<QTreeView *>(widget);
            tree && tree->selectionBehavior() == QAbstractItemView::SelectRows)
            tree->setAllColumnsShowFocus(true);
        // A combo box's edit puts its text 1px further in and 1px higher than QLineEdit's
        // margins and centring do.
        if (auto edit = qobject_cast<QLineEdit *>(widget)) {
            if (qobject_cast<QComboBox *>(edit->parentWidget()))
                edit->setTextMargins(1, -2, 0, 0);
            // A spin box's puts it 3px further in, 1px higher.
            if (qobject_cast<QAbstractSpinBox *>(edit->parentWidget()))
                edit->setTextMargins(3, -2, 0, 0);
        }
    }

    void unpolish(QWidget *widget) override
    {
        if (hasHotState(widget))
            widget->setAttribute(Qt::WA_Hover, false);
        if (auto menu = qobject_cast<QMenu *>(widget)) {
            menu->setAttribute(Qt::WA_TranslucentBackground, false);
            menu->setContentsMargins(0, 0, 0, 0);
        }
        if (isTip(widget)) {
            widget->setAttribute(Qt::WA_TranslucentBackground, false);
            widget->setContentsMargins(0, 0, 0, 0);
        }
        QProxyStyle::unpolish(widget);
    }

    void drawPrimitive(PrimitiveElement element, const QStyleOption *option, QPainter *painter,
                       const QWidget *widget) const override
    {
        switch (element) {
        case PE_PanelButtonCommand:
            if (pushButton(option, painter))
                return;
            break;
        case PE_FrameDefaultButton:
            // The default look is a frame of the button's own bitmap.
            return;
        case PE_IndicatorCheckBox: {
            // [Button.CheckBox]: 13x13, 12 frames, unchecked, checked and mixed, each normal,
            // hot, pressed, disabled.
            int mark = option->state & State_NoChange ? 2 : option->state & State_On ? 1 : 0;
            QRect r(option->rect.topLeft(), QSize(13, 13));
            if (luna::draw(painter, r, QStringLiteral("check"), mark * 4 + stateIndex(option),
                           12, {}))
                return;
            break;
        }
        case PE_IndicatorRadioButton: {
            // [Button.RadioButton]: 13x13, 8 frames, unchecked then checked.
            int mark = option->state & State_On ? 1 : 0;
            QRect r(option->rect.topLeft(), QSize(13, 13));
            if (luna::draw(painter, r, QStringLiteral("radio"), mark * 4 + stateIndex(option),
                           8, {}))
                return;
            break;
        }
        case PE_PanelLineEdit:
            // XP fills the whole inside of the border, where the Windows style leaves the
            // frame's inner pixel the window's colour.
            if (auto frame = qstyleoption_cast<const QStyleOptionFrame *>(option)) {
                if (frame->lineWidth > 0) {
                    painter->fillRect(option->rect.adjusted(1, 1, -1, -1),
                                      option->palette.brush(QPalette::Base));
                    proxy()->drawPrimitive(PE_FrameLineEdit, option, painter, widget);
                    return;
                }
                // A disabled combo box's or spin box's edit is the window's colour, as XP's.
                if (!(option->state & State_Enabled) && widget &&
                    (qobject_cast<const QComboBox *>(widget->parentWidget()) ||
                     qobject_cast<const QAbstractSpinBox *>(widget->parentWidget()))) {
                    painter->fillRect(option->rect, option->palette.brush(QPalette::Window));
                    return;
                }
            }
            break;
        case PE_Frame:
            // [ListView], [TreeView] and a bordered edit: 1px of border, then 1px of the
            // background.
            if (option->state & State_Sunken && qobject_cast<const QAbstractScrollArea *>(widget)) {
                viewFrame(option, painter, widget);
                return;
            }
            break;
        case PE_IndicatorBranch:
            if (auto tree = qobject_cast<const QTreeView *>(widget)) {
                treeBranch(option, painter, tree);
                return;
            }
            break;
        case PE_IndicatorItemViewItemCheck:
            proxy()->drawPrimitive(PE_IndicatorCheckBox, option, painter, widget);
            return;
        case PE_FrameFocusRect:
            // QTreeView's own rectangle round the current row: viewItem has drawn it.
            if (!widget && qobject_cast<const QTreeView *>(option->styleObject))
                return;
            // DrawFocusRect inverts every other pixel, text included, where the Windows style
            // paints them in the background's inverse.
            if (proxy()->styleHint(SH_UnderlineShortcut, option, widget) ||
                option->state & State_KeyboardFocusChange)
                xorFocusRect(painter, option->rect, Qt::white);
            return;
        case PE_FrameTabWidget:
            if (auto frame = qstyleoption_cast<const QStyleOptionTabWidgetFrame *>(option)) {
                if (tabPane(frame, painter))
                    return;
            }
            break;
        case PE_PanelMenu:
            if (qobject_cast<const QMenu *>(widget)) {
                menuPanel(option, painter);
                return;
            }
            break;
        case PE_FrameMenu:
            // Drawn with the panel.
            if (qobject_cast<const QMenu *>(widget))
                return;
            break;
        case PE_PanelTipLabel:
            if (isTip(widget)) {
                // COLOR_INFOBK in a 1px COLOR_INFOTEXT border, with a menu's shadow.
                // QToolTip makes it a pixel taller for fonts of Tahoma's metrics; XP doesn't.
                const QFontMetrics metrics = widget->fontMetrics();
                const int extra = metrics.descent() == 2 && metrics.ascent() >= 11 ? 1 : 0;
                const QRect r = option->rect.adjusted(0, 0, -ShadowSize, -ShadowSize - extra);
                painter->fillRect(r, option->palette.toolTipText());
                painter->fillRect(r.adjusted(1, 1, -1, -1), option->palette.toolTipBase());
                dropShadow(painter, r);
                return;
            }
            break;
        case PE_PanelToolBar:
            // Drawn by CE_ToolBar.
            if (lunaToolBars())
                return;
            break;
        case PE_IndicatorToolBarHandle: {
            // [Rebar.Gripper], a column of dots 4px apart, or [Rebar.GripperVert], a row.
            const bool across = option->state & State_Horizontal;
            const QRect r = option->rect;
            if (across ? luna::draw(painter, {r.x() + 1, r.y(), 6, r.height()},
                                    QStringLiteral("toolbar-gripper"), 0, 1,
                                    QMargins(2, 4, 1, 2), true)
                       : luna::draw(painter, {r.x(), r.y() + 1, r.width(), 6},
                                    QStringLiteral("toolbar-gripper-vertical"), 0, 1,
                                    QMargins(3, 2, 3, 1), true))
                return;
            break;
        }
        case PE_IndicatorToolBarSeparator: {
            // [Toolbar.Separator], a line down, or [Toolbar.SeparatorVert], one across.
            const bool across = option->state & State_Horizontal;
            if (across ? luna::draw(painter, option->rect, QStringLiteral("toolbar-separator"), 0,
                                    1, QMargins(5, 2, 2, 1), true)
                       : luna::draw(painter, option->rect,
                                    QStringLiteral("toolbar-separator-vertical"), 0, 1,
                                    QMargins(2, 5, 1, 1), true))
                return;
            break;
        }
        case PE_FrameLineEdit:
            painter->save();
            painter->setPen(editBorder);
            painter->setBrush(Qt::NoBrush);
            painter->drawRect(option->rect.adjusted(0, 0, -1, -1));
            painter->restore();
            return;
        default:
            break;
        }
        QProxyStyle::drawPrimitive(element, option, painter, widget);
    }

    void drawControl(ControlElement element, const QStyleOption *option, QPainter *painter,
                     const QWidget *widget) const override
    {
        switch (element) {
        case CE_PushButtonBevel:
            // The whole button is the bitmap, its default look included.
            if (pushButton(option, painter))
                return;
            break;
        case CE_PushButtonLabel:
        case CE_CheckBoxLabel:
        case CE_RadioButtonLabel:
            if (!(option->state & State_Enabled)) {
                QStyleOptionButton button(*qstyleoption_cast<const QStyleOptionButton *>(option));
                button.palette.setColor(QPalette::Disabled, QPalette::ButtonText,
                                        buttonDisabledText);
                button.palette.setColor(QPalette::Disabled, QPalette::WindowText,
                                        buttonDisabledText);
                QProxyStyle::drawControl(element, &button, painter, widget);
                return;
            }
            break;
        case CE_ComboBoxLabel:
            if (auto box = qstyleoption_cast<const QStyleOptionComboBox *>(option)) {
                if (comboBoxLabel(box, painter))
                    return;
            }
            break;
        case CE_TabBarTabShape:
            if (auto tab = qstyleoption_cast<const QStyleOptionTab *>(option)) {
                if (tabShape(tab, painter, widget))
                    return;
            }
            break;
        case CE_TabBarTabLabel:
            if (auto tab = qstyleoption_cast<const QStyleOptionTab *>(option)) {
                if (tabLabel(tab, painter, widget))
                    return;
            }
            break;
        case CE_MenuItem:
            if (auto item = qstyleoption_cast<const QStyleOptionMenuItem *>(option)) {
                menuItem(item, painter, widget);
                return;
            }
            break;
        case CE_MenuBarItem:
            if (auto item = qstyleoption_cast<const QStyleOptionMenuItem *>(option)) {
                menuBarItem(item, painter, widget);
                return;
            }
            break;
        case CE_MenuBarEmptyArea:
            // COLOR_MENUBAR, and a white line along the bottom, which an open menu covers.
            painter->fillRect(option->rect, option->palette.window());
            painter->fillRect(QRect(option->rect.left(), option->rect.bottom(),
                                    option->rect.width(), 1),
                              option->palette.light());
            return;
        case CE_MenuEmptyArea:
            return;
        case CE_Header:
            if (auto section = qstyleoption_cast<const QStyleOptionHeader *>(option)) {
                if (header(section, painter))
                    return;
            }
            break;
        case CE_HeaderEmptyArea:
            // [Header] itself: past the last section.
            if (option->state & State_Horizontal &&
                luna::draw(painter, option->rect, QStringLiteral("header-background"), 0, 1,
                           QMargins(0, 0, 0, 3), true))
                return;
            break;
        case CE_ItemViewItem:
            if (auto item = qstyleoption_cast<const QStyleOptionViewItem *>(option)) {
                auto tree = qobject_cast<const QTreeView *>(widget);
                if (tree && item->decorationPosition == QStyleOptionViewItem::Left) {
                    viewItem(item, painter, tree);
                    return;
                }
                // Other views but list boxes show the selection grey without the focus.
                if (auto view = qobject_cast<const QAbstractItemView *>(widget);
                    view && item->state & State_Selected && !listBox(view) && !viewFocused(view)) {
                    QStyleOptionViewItem grey(*item);
                    grey.palette.setBrush(QPalette::Highlight, item->palette.window());
                    grey.palette.setBrush(QPalette::HighlightedText, item->palette.text());
                    QProxyStyle::drawControl(element, &grey, painter, widget);
                    return;
                }
            }
            break;
        case CE_ToolBar:
            if (lunaToolBars()) {
                toolBar(option, painter, widget);
                return;
            }
            break;
        case CE_ProgressBar:
            // Whole, as the base style would place the chunks by its own rect.
            if (auto bar = qstyleoption_cast<const QStyleOptionProgressBar *>(option)) {
                if (progressBar(bar, painter, widget))
                    return;
            }
            break;
        default:
            break;
        }
        QProxyStyle::drawControl(element, option, painter, widget);
    }

    void drawComplexControl(ComplexControl control, const QStyleOptionComplex *option,
                            QPainter *painter, const QWidget *widget) const override
    {
        if (control == CC_GroupBox) {
            if (auto box = qstyleoption_cast<const QStyleOptionGroupBox *>(option)) {
                if (groupBox(box, painter, widget))
                    return;
            }
        }
        if (control == CC_ScrollBar) {
            if (auto bar = qstyleoption_cast<const QStyleOptionSlider *>(option)) {
                if (scrollBar(bar, painter))
                    return;
            }
        }
        if (control == CC_ComboBox) {
            if (auto box = qstyleoption_cast<const QStyleOptionComboBox *>(option)) {
                if (comboBox(box, painter))
                    return;
            }
        }
        if (control == CC_SpinBox) {
            if (auto box = qstyleoption_cast<const QStyleOptionSpinBox *>(option)) {
                if (spinBox(box, painter))
                    return;
            }
        }
        if (control == CC_Slider) {
            if (auto bar = qstyleoption_cast<const QStyleOptionSlider *>(option)) {
                if (slider(bar, painter, widget))
                    return;
            }
        }
        if (control == CC_ToolButton && lunaToolBars()) {
            if (auto button = qstyleoption_cast<const QStyleOptionToolButton *>(option)) {
                if (widget && widget->inherits("QToolBarExtension"))
                    toolBarChevron(button, painter);
                else
                    toolButton(button, painter, widget);
                return;
            }
        }
        QProxyStyle::drawComplexControl(control, option, painter, widget);
    }

    QRect subControlRect(ComplexControl control, const QStyleOptionComplex *option,
                         SubControl sub, const QWidget *widget) const override
    {
        if (control == CC_GroupBox && !(option->subControls & SC_GroupBoxCheckBox)) {
            auto box = qstyleoption_cast<const QStyleOptionGroupBox *>(option);
            const QRect r = option->rect;
            const int textHeight = option->fontMetrics.height();
            switch (sub) {
            case SC_GroupBoxLabel:
                if (box && !box->text.isEmpty())
                    return {r.x() + GroupBoxLabelX, r.y(),
                            option->fontMetrics.horizontalAdvance(box->text, Qt::TextShowMnemonic),
                            textHeight};
                return {};
            case SC_GroupBoxFrame:
                return r.adjusted(0, GroupBoxLineY, 0, 0);
            case SC_GroupBoxContents:
                return r.adjusted(GroupBoxCorner, textHeight, -GroupBoxCorner, -GroupBoxCorner);
            default:
                break;
            }
        }
        if (control == CC_ScrollBar) {
            if (auto bar = qstyleoption_cast<const QStyleOptionSlider *>(option))
                return scrollBarRect(bar, sub);
        }
        if (control == CC_ComboBox) {
            // [Combobox]: a 1px border; the drop-down button inside it at the right,
            // SM_CXVSCROLL wide; the edit, or a drop-down list's text, 2px inside the border,
            // ending 2px before the button.
            const QRect r = option->rect;
            const QRect button(r.right() - ComboButtonWidth, r.y() + 1, ComboButtonWidth,
                               r.height() - 2);
            switch (sub) {
            case SC_ComboBoxFrame:
            case SC_ComboBoxListBoxPopup:
                return r;
            case SC_ComboBoxArrow:
                return visualRect(option->direction, r, button);
            case SC_ComboBoxEditField:
                return visualRect(option->direction, r,
                                  QRect(r.x() + 3, r.y() + 3, r.width() - 6 - ComboButtonWidth,
                                        r.height() - 6));
            default:
                break;
            }
        }
        if (control == CC_SpinBox) {
            if (auto box = qstyleoption_cast<const QStyleOptionSpinBox *>(option))
                return spinBoxRect(box, sub);
        }
        if (control == CC_Slider && lunaSliders()) {
            if (auto bar = qstyleoption_cast<const QStyleOptionSlider *>(option);
                bar && (sub == SC_SliderGroove || sub == SC_SliderHandle))
                return sliderRect(bar, sub);
        }
        if (control == CC_ToolButton && lunaToolBars()) {
            if (auto button = qstyleoption_cast<const QStyleOptionToolButton *>(option);
                button && button->features & QStyleOptionToolButton::MenuButtonPopup) {
                const QRect r = option->rect;
                const int main = r.width() - ToolMenuWidth;
                if (sub == SC_ToolButton)
                    return visualRect(option->direction, r, {r.x(), r.y(), main, r.height()});
                if (sub == SC_ToolButtonMenu)
                    return visualRect(option->direction, r,
                                      {r.x() + main, r.y(), ToolMenuWidth, r.height()});
            }
        }
        return QProxyStyle::subControlRect(control, option, sub, widget);
    }

    QRect subElementRect(SubElement element, const QStyleOption *option,
                         const QWidget *widget) const override
    {
        switch (element) {
        case SE_TabWidgetTabContents:
            // A property sheet's page: on the tab control's display area.
            if (auto frame = qstyleoption_cast<const QStyleOptionTabWidgetFrame *>(option)) {
                if (lunaTabs())
                    return tabContents(
                        proxy()->subElementRect(SE_TabWidgetTabPane, option, widget),
                        frame->shape);
            }
            break;
        case SE_TabBarTabText:
            if (auto tab = qstyleoption_cast<const QStyleOptionTab *>(option)) {
                if (lunaTabs())
                    return tabText(tab);
            }
            break;
        default:
            break;
        }
        return QProxyStyle::subElementRect(element, option, widget);
    }

    int pixelMetric(PixelMetric metric, const QStyleOption *option,
                    const QWidget *widget) const override
    {
        if (auto tab = qstyleoption_cast<const QStyleOptionTab *>(option);
            tab && lunaTabs()) {
            // A tab is its text's size and 12 along, 5 across, or 7 on the left and right
            // (TCM_GETITEMRECT).
            if (metric == PM_TabBarTabHSpace)
                return 12;
            if (metric == PM_TabBarTabVSpace)
                return sideways(tab->shape) ? 7 : 5;
            // Asked with an option that has only the shape, to place a tab widget's pane.
            if (metric == PM_TabBarBaseOverlap)
                return tabOverlap(tab->shape);
        }
        switch (metric) {
        case PM_TreeViewIndentation:
            return TreeIndent;
        case PM_ButtonDefaultIndicator:
        case PM_ButtonShiftHorizontal:
        case PM_ButtonShiftVertical:
            return 0;
        case PM_IndicatorWidth:
        case PM_IndicatorHeight:
        case PM_ExclusiveIndicatorWidth:
        case PM_ExclusiveIndicatorHeight:
            return 13;
        case PM_CheckBoxLabelSpacing:
        case PM_RadioButtonLabelSpacing:
            // The label's text 4px after the box (Notepad's Find dialog).
            return 4;
        case PM_ScrollBarExtent:
            // SM_CXVSCROLL, SM_CYHSCROLL.
            return 17;
        case PM_ScrollBarSliderMin:
            return ScrollThumbMin;
        case PM_SliderLength:
            return SliderBreadth;
        case PM_SliderThickness:
        case PM_SliderControlThickness:
            return SliderLength;
        case PM_MenuPanelWidth:
            // The border is drawn with the panel (menuPanel), as part of the margins.
            return 0;
        case PM_MenuHMargin:
        case PM_MenuVMargin:
            return MenuFrame;
        case PM_MenuBarPanelWidth:
        case PM_MenuBarHMargin:
        case PM_MenuBarVMargin:
        case PM_MenuBarItemSpacing:
            return 0;
        case PM_ToolBarFrameWidth:
        case PM_ToolBarItemSpacing:
            return 0;
        case PM_ToolBarItemMargin:
            // The lines between tool bars, above and below the buttons.
            return 1;
        case PM_ToolBarHandleExtent:
            // The buttons start 12px in.
            return 11;
        case PM_ToolBarSeparatorExtent:
            return 8;
        case PM_ToolBarExtensionExtent:
            // [Rebar.Chevron].
            return 17;
        case PM_FocusFrameHMargin:
            // Item views' text 2px in, as XP's list boxes' (a combo box's list): Qt's
            // delegates put it this and 1px more in.
            return 1;
        default:
            return QProxyStyle::pixelMetric(metric, option, widget);
        }
    }

    QSize sizeFromContents(ContentsType type, const QStyleOption *option, const QSize &contents,
                           const QWidget *widget) const override
    {
        if (type == CT_ComboBox) {
            // As XP sizes a combo box for its font: the text's height and 8px, 21px for
            // Tahoma 8pt. Across, the text 4px in, then 1px, the gap, the button and the border.
            return {contents.width() + 4 + 1 + 2 + ComboButtonWidth + 1,
                    option->fontMetrics.height() + 8};
        }
        if (type == CT_SpinBox) {
            // An edit for its font, 20px tall for Tahoma 8pt, its text 5px in, and the buttons.
            auto box = qstyleoption_cast<const QStyleOptionSpinBox *>(option);
            const bool buttons = !box || box->buttonSymbols != QAbstractSpinBox::NoButtons;
            return {contents.width() + 5 + 3 + (buttons ? ComboButtonWidth : 0),
                    option->fontMetrics.height() + 7};
        }
        if (type == CT_Slider && lunaSliders()) {
            // Room for the thumb and its ticks, 30px with ticks below, as XP's dialogs give it.
            if (auto bar = qstyleoption_cast<const QStyleOptionSlider *>(option)) {
                const int across = sliderThumbY(bar) + SliderLength +
                                   (bar->tickPosition & QSlider::TicksBelow ? 6 : 2);
                return bar->orientation == Qt::Horizontal ? QSize(contents.width(), across)
                                                          : QSize(across, contents.height());
            }
        }
        if (type == CT_ToolButton && lunaToolBars()) {
            if (auto button = qstyleoption_cast<const QStyleOptionToolButton *>(option))
                return toolButtonSize(button);
        }
        if (type == CT_ItemViewItem) {
            if (auto item = qstyleoption_cast<const QStyleOptionViewItem *>(option)) {
                auto tree = qobject_cast<const QTreeView *>(widget);
                if (tree && item->decorationPosition == QStyleOptionViewItem::Left) {
                    const QSize base = QProxyStyle::sizeFromContents(type, option, contents, widget);
                    return viewItemSize(item, tree, base);
                }
            }
        }
        if (type == CT_HeaderSection) {
            if (auto section = qstyleoption_cast<const QStyleOptionHeader *>(option)) {
                const int arrow = section->sortIndicator == QStyleOptionHeader::None
                                      ? 0
                                      : HeaderSortedLeft - HeaderTextLeft + HeaderArrowRight -
                                            HeaderTextRight;
                const int icon = section->icon.isNull() ? 0 : ViewIcon + TreeIconGap;
                const QSize text = section->fontMetrics.size(0, section->text);
                return {HeaderTextLeft + icon + text.width() + arrow + HeaderTextRight,
                        qMax(text.height(), section->icon.isNull() ? 0 : ViewIcon) + 7};
            }
        }
        if (type == CT_MenuItem) {
            if (auto item = qstyleoption_cast<const QStyleOptionMenuItem *>(option))
                return menuItemSize(item, contents, widget);
        }
        if (type == CT_MenuBarItem) {
            // The text 6px in from each side and 2px down, in an item SM_CYMENU - 1 tall.
            if (contents.isEmpty())
                return contents;
            return {contents.width() + 2 * MenuBarItemHMargin, MenuBarItemHeight};
        }
        if (type == CT_TabBarTab) {
            // Room for the selected tab to grow into (tabItem).
            if (auto tab = qstyleoption_cast<const QStyleOptionTab *>(option);
                tab && lunaTabs())
                return contents + (tab->rect.size() - tabItem(tab).size());
        }
        return QProxyStyle::sizeFromContents(type, option, contents, widget);
    }

    int styleHint(StyleHint hint, const QStyleOption *option, const QWidget *widget,
                  QStyleHintReturn *data) const override
    {
        switch (hint) {
        case SH_GroupBox_TextLabelColor:
            return int(groupBoxText);
        case SH_ComboBox_PopupFrameStyle:
            // XP's list: a 1px black border.
            return QFrame::Box | QFrame::Plain;
        case SH_MainWindow_SpaceBelowMenuBar:
            // The menu bar's white line, below its items (CE_MenuBarEmptyArea).
            return 1;
        case SH_EtchDisabledText:
        case SH_DitherDisabledText:
            // Themed controls draw disabled text flat, in their own grey.
            return 0;
        case SH_ToolTip_WakeUpDelay:
            // The double-click time.
            return 500;
        default:
            return QProxyStyle::styleHint(hint, option, widget, data);
        }
    }

    // A disabled icon as comctl32 draws a 32-bit image list's (ILS_SATURATE): grey, by the
    // weights of BT.709 with red's and blue's swapped, at 150/255 of its opacity.
    QPixmap generatedIconPixmap(QIcon::Mode mode, const QPixmap &pixmap,
                                const QStyleOption *option) const override
    {
        if (mode != QIcon::Disabled)
            return QProxyStyle::generatedIconPixmap(mode, pixmap, option);
        QImage image = pixmap.toImage().convertToFormat(QImage::Format_ARGB32);
        for (int y = 0; y < image.height(); ++y) {
            auto *line = reinterpret_cast<QRgb *>(image.scanLine(y));
            for (int x = 0; x < image.width(); ++x) {
                const QRgb c = line[x];
                const int grey = (722 * qRed(c) + 7152 * qGreen(c) + 2126 * qBlue(c)) / 10000;
                line[x] = qRgba(grey, grey, grey, qAlpha(c) * 150 / 255);
            }
        }
        QPixmap out = QPixmap::fromImage(image);
        out.setDevicePixelRatio(pixmap.devicePixelRatio());
        return out;
    }

private:
    // QToolTip's window, a private class.
    static bool isTip(const QWidget *widget) { return widget && widget->inherits("QTipLabel"); }

    static bool lunaToolBars() { return !luna::frame(QStringLiteral("tool-button"), 0, 6).isNull(); }

    // A tool bar as a band of a rebar. [Rebar], 320x13 within SizingMargins 0, 0, 0, 4, is
    // stretched over all the tool bars on that side of the window. A line of bandEdge ends each
    // line of them, a white one starting the next; the same two part two on a line. The margin
    // above the first line, which XP's hasn't, repeats the row below it.
    static void toolBar(const QStyleOption *option, QPainter *painter, const QWidget *widget)
    {
        const QRect r = option->rect;
        QRect all = r;
        auto bar = qobject_cast<const QToolBar *>(widget);
        auto window = bar ? qobject_cast<const QMainWindow *>(bar->parentWidget()) : nullptr;
        if (window && !bar->isFloating()) {
            const auto bars = window->findChildren<QToolBar *>(Qt::FindDirectChildrenOnly);
            for (const QToolBar *other : bars) {
                if (other->isVisible() && !other->isFloating() &&
                    window->toolBarArea(other) == window->toolBarArea(bar))
                    all |= other->geometry().translated(-bar->pos());
            }
        }
        painter->save();
        painter->setClipRect(r, Qt::IntersectClip);
        const QRect image = all.adjusted(0, 1, 0, 0);
        for (int up : {1, 0})
            luna::draw(painter, image.translated(0, -up), QStringLiteral("toolbar"), 0, 1,
                       QMargins(0, 0, 0, 4));
        const bool across = option->state & State_Horizontal;
        painter->fillRect(across ? QRect(r.left(), r.bottom(), r.width(), 1)
                                 : QRect(r.right(), r.top(), 1, r.height()),
                          bandEdge);
        if (across ? r.left() > all.left() : r.top() > all.top()) {
            painter->fillRect(across ? QRect(r.left(), r.top(), 1, r.height())
                                     : QRect(r.left(), r.top(), r.width(), 1),
                              bandEdge);
            painter->fillRect(across ? QRect(r.left() + 1, r.top(), 1, r.height())
                                     : QRect(r.left(), r.top() + 1, r.width(), 1),
                              Qt::white);
        }
        if (across ? r.top() > all.top() : r.left() > all.left())
            painter->fillRect(across ? QRect(r.left(), r.top(), r.width(), 1)
                                     : QRect(r.left(), r.top(), 1, r.height()),
                              Qt::white);
        painter->restore();
    }

    // [Rebar.Chevron], for the buttons that don't fit: a tool button with a 10x9 glyph at its
    // top, 6 frames.
    static void toolBarChevron(const QStyleOptionToolButton *button, QPainter *painter)
    {
        const QRect r = button->rect;
        const int index = stateIndex(button);
        luna::draw(painter, r, QStringLiteral("tool-button"), index, 6, QMargins(4, 4, 4, 4));
        const QImage glyph = luna::frame(QStringLiteral("toolbar-chevron"), index, 6);
        painter->drawImage(r.x() + (r.width() - glyph.width()) / 2, r.y(), glyph);
    }

    // Tool buttons as comctl32 lays them out (TB_GETITEMRECT, and the pixels), an icon 16px
    // wide standing for any: the icon alone 4px in; the text beside it 4px after an icon 3px
    // in, or alone 2px in; the text under it, each centred. ToolMenuWidth is the arrow's part of
    // a button with its own menu button, ToolArrowWidth the room for a menu's arrow (more
    // without an icon, none under one).
    static constexpr int ToolMenuWidth = 13;
    static constexpr int ToolSplitExtra = 19;
    static constexpr int ToolArrowExtra = 7;
    static constexpr int ToolTextArrowExtra = 9;

    // What a button shows: Qt draws one without an icon as its text alone.
    static Qt::ToolButtonStyle toolContent(const QStyleOptionToolButton *button)
    {
        const bool icon =
            !button->icon.isNull() || button->features & QStyleOptionToolButton::Arrow;
        if (!icon && !button->text.isEmpty())
            return Qt::ToolButtonTextOnly;
        return button->text.isEmpty() ? Qt::ToolButtonIconOnly : button->toolButtonStyle;
    }

    static QSize toolButtonSize(const QStyleOptionToolButton *button)
    {
        const Qt::ToolButtonStyle content = toolContent(button);
        const QSize icon = button->iconSize;
        const QSize text = button->fontMetrics.size(Qt::TextShowMnemonic, button->text);
        const bool split = button->features & QStyleOptionToolButton::MenuButtonPopup;
        const bool menu = !split && button->features & QStyleOptionToolButton::HasMenu;
        int arrow = split ? ToolSplitExtra : menu ? ToolArrowExtra : 0;
        QSize size;
        switch (content) {
        case Qt::ToolButtonTextOnly:
            if (menu)
                arrow = ToolTextArrowExtra;
            size = {text.width() + 11, text.height() + 9};
            break;
        case Qt::ToolButtonTextBesideIcon:
            size = {icon.width() + text.width() + 15, qMax(icon.height() + 14, text.height() + 9)};
            break;
        case Qt::ToolButtonTextUnderIcon:
            size = {qMax(icon.width() + 8, text.width() + 11), icon.height() + text.height() + 15};
            if (menu)
                arrow = qMax(0, icon.width() + 9 + 2 * 3 - size.width());
            break;
        default:
            size = {icon.width() + 8, icon.height() + 14};
            break;
        }
        return {size.width() + arrow, size.height()};
    }

    // [Toolbar.Button], 6 frames of 20x23 (normal, hot, pressed, disabled, checked, checked and
    // hot); with its own menu button, [Toolbar.SplitButton] and [Toolbar.SplitButtonDropdown].
    // A button that isn't flat (autoRaise), as Win32 has none, is a push button. Pressed or
    // checked, the icon and text move 1px right and down (with the text under, only right);
    // pressed, the text is white.
    void toolButton(const QStyleOptionToolButton *button, QPainter *painter,
                    const QWidget *widget) const
    {
        const QRect r = button->rect;
        const bool enabled = button->state & State_Enabled;
        const bool flat = button->state & State_AutoRaise;
        const bool on = button->state & State_On;
        const bool split = button->features & QStyleOptionToolButton::MenuButtonPopup;
        const bool menu = !split && button->features & QStyleOptionToolButton::HasMenu;
        const bool sunken = enabled && button->state & State_Sunken;
        const bool pressed = sunken && (!split || button->activeSubControls & SC_ToolButton);
        // The keyboard's button is hot, as a tool bar's.
        const bool hot = button->state & State_MouseOver || (flat && button->state & State_HasFocus);
        auto look = [&](bool down) {
            return !enabled ? 3 : down ? 2 : on ? (hot ? 5 : 4) : hot || sunken ? 1 : 0;
        };

        const QRect mainRect = proxy()->subControlRect(CC_ToolButton, button, SC_ToolButton, widget);
        const QRect menuRect =
            proxy()->subControlRect(CC_ToolButton, button, SC_ToolButtonMenu, widget);
        if (!flat) {
            luna::draw(painter, r, QStringLiteral("button"),
                       !enabled ? 3 : sunken || on ? 2 : hot ? 1 : 0, 5, QMargins(8, 9, 8, 9));
            if (button->state & State_HasFocus) {
                QStyleOptionFocusRect focus;
                focus.QStyleOption::operator=(*button);
                focus.rect = r.adjusted(3, 3, -3, -3);
                proxy()->drawPrimitive(PE_FrameFocusRect, &focus, painter, widget);
            }
        } else if (split) {
            luna::draw(painter, mainRect, QStringLiteral("tool-button-split"), look(pressed), 6,
                       QMargins(4, 4, 2, 4));
            luna::draw(painter, menuRect, QStringLiteral("tool-button-menu"), look(sunken), 6,
                       QMargins(2, 4, 4, 4));
        } else {
            luna::draw(painter, r, QStringLiteral("tool-button"), look(pressed), 6,
                       QMargins(4, 4, 4, 4));
        }

        // The icon's and the text's places, left to right.
        const Qt::ToolButtonStyle content = toolContent(button);
        const QSize icon = button->iconSize;
        const QSize text = button->fontMetrics.size(Qt::TextShowMnemonic, button->text);
        const int width = split ? r.width() - ToolMenuWidth : r.width();
        QRect iconRect(r.topLeft(), icon), textRect(r.topLeft(), text);
        int end = width - 2;
        iconRect.translate(0, (r.height() - icon.height()) / 2);
        textRect.translate(0, (r.height() - text.height()) / 2);
        switch (content) {
        case Qt::ToolButtonTextOnly:
            // A disabled one's 3px further in.
            textRect.translate(flat ? (enabled ? 2 : 5) : (width - text.width() - (menu ? 9 : 0)) / 2, 0);
            break;
        case Qt::ToolButtonTextBesideIcon:
            iconRect.translate(split ? 7 : 3, 0);
            textRect.translate((split ? 7 : 3) + icon.width() + 4, 0);
            break;
        case Qt::ToolButtonTextUnderIcon: {
            const int top = (r.height() - icon.height() - 1 - text.height()) / 2;
            iconRect.moveTop(r.y() + top);
            textRect.moveTop(r.y() + top + icon.height() + 1);
            iconRect.translate(menu ? (width - icon.width() - 9) / 2
                                    : (width - icon.width()) / 2 + (split ? 1 : 0), 0);
            textRect.translate(qMax(0, (width - text.width()) / 2) + (split ? 1 : 0), 0);
            break;
        }
        default:
            iconRect.translate(menu ? (width - icon.width() - ToolArrowExtra) / 2
                                    : (width - icon.width()) / 2 + (split ? 1 : 0), 0);
            break;
        }
        if (menu && content != Qt::ToolButtonTextUnderIcon)
            end = r.width() - 9;
        textRect.setRight(qMin(textRect.right(), r.x() + end - 1));
        const int down = content == Qt::ToolButtonTextUnderIcon ? 0 : 1;
        if (flat && (pressed || on)) {
            iconRect.translate(1, down);
            textRect.translate(1, down);
        }
        iconRect = visualRect(button->direction, r, iconRect);
        textRect = visualRect(button->direction, r, textRect);

        if (content != Qt::ToolButtonTextOnly) {
            if (button->features & QStyleOptionToolButton::Arrow) {
                static constexpr PrimitiveElement arrows[] = {
                    PE_CustomBase, PE_IndicatorArrowUp, PE_IndicatorArrowDown,
                    PE_IndicatorArrowLeft, PE_IndicatorArrowRight};
                if (button->arrowType != Qt::NoArrow) {
                    QStyleOption arrow = *button;
                    arrow.rect = iconRect;
                    proxy()->drawPrimitive(arrows[button->arrowType], &arrow, painter, widget);
                }
            } else {
                const QPixmap pixmap = button->icon.pixmap(
                    icon, painter->device()->devicePixelRatio(),
                    !enabled ? QIcon::Disabled : hot && flat ? QIcon::Active : QIcon::Normal,
                    on ? QIcon::On : QIcon::Off);
                proxy()->drawItemPixmap(painter, iconRect, Qt::AlignCenter, pixmap);
            }
        }
        if (content != Qt::ToolButtonIconOnly) {
            painter->save();
            painter->setFont(button->font);
            int flags = Qt::AlignLeft | Qt::AlignVCenter | Qt::TextShowMnemonic;
            if (!proxy()->styleHint(SH_UnderlineShortcut, button, widget))
                flags |= Qt::TextHideMnemonic;
            QString shown = button->text;
            if (textRect.width() < text.width())
                shown = button->fontMetrics.elidedText(shown, Qt::ElideRight, textRect.width(),
                                                       Qt::TextShowMnemonic);
            if (!enabled && flat) {
                // Etched: COLOR_BTNHIGHLIGHT under COLOR_BTNSHADOW.
                painter->setPen(button->palette.color(QPalette::Light));
                painter->drawText(textRect.translated(1, 1), flags, shown);
                painter->setPen(button->palette.color(QPalette::Dark));
            } else {
                // [Toolbar(Pressed)] TextColor.
                painter->setPen(!enabled           ? buttonDisabledText
                                : flat && pressed ? QColor(Qt::white)
                                                  : button->palette.color(QPalette::ButtonText));
            }
            painter->drawText(textRect, flags, shown);
            painter->restore();
        }

        // The arrow, 5x3: in its own part, within its margins; else before the right edge, or
        // beside the icon with the text under it.
        if (split || menu) {
            const QImage glyph =
                luna::frame(QStringLiteral("tool-button-menu-glyph"), enabled ? 0 : 3, 6);
            QRect at(QPoint(), glyph.size());
            if (split)
                at.moveTo(r.right() - 9, r.y() + 4 + (r.height() - 8 - glyph.height()) / 2);
            else if (content == Qt::ToolButtonTextUnderIcon)
                at.moveTo(r.x() + (width - icon.width() - 9) / 2 + icon.width() + 4,
                          r.y() + (r.height() - icon.height() - 1 - text.height()) / 2);
            else
                at.moveTo(r.right() - 8, r.y() + r.height() / 2 - 1);
            painter->drawImage(visualRect(button->direction, r, at).topLeft(), glyph);
        }
    }

    // [Button.GroupBox]: the outline 6px down, through the label's middle; the label 9px in,
    // the line stopping 7px in and starting again 2px after it.
    static constexpr int GroupBoxLineY = 6;
    static constexpr int GroupBoxLabelX = 9;
    static constexpr int GroupBoxCorner = 4;

    // [Button.PushButton]: 5 frames of 20x23, normal, hot, pressed, disabled and default,
    // within SizingMargins 8, 8, 9, 9. A focused or default button shows the default frame
    // unless hot or pressed.
    bool pushButton(const QStyleOption *option, QPainter *painter) const
    {
        int index = stateIndex(option);
        if (index == 0) {
            auto button = qstyleoption_cast<const QStyleOptionButton *>(option);
            if (option->state & (State_On) ||
                (button && button->features & QStyleOptionButton::DefaultButton))
                index = option->state & State_On ? 2 : 4;
        }
        return luna::draw(painter, option->rect, QStringLiteral("button"), index, 5,
                          QMargins(8, 9, 8, 9));
    }

    // SM_CXVSCROLL: the drop-down button's width.
    static constexpr int ComboButtonWidth = 17;

    // [Combobox]: a 1px border (BorderColor) round a white field; disabled, the border is grey
    // and the field FillColor, with a disabled drop-down list's text box the window's colour
    // and 1px bigger. The drop-down button ([Combobox.DropDownButton]), 4 frames of 15x16
    // (normal, hot, pressed, disabled) within SizingMargins 3, its 10x7 glyph (the same frames)
    // centred, rounded down. The button is hot while the pointer is over a drop-down list, but
    // only over the button of one with an edit, and normal while the list is open. A focused
    // drop-down list fills its text's box with the selection's colour, and draws a focus
    // rectangle on its edge.
    bool comboBox(const QStyleOptionComboBox *box, QPainter *painter) const
    {
        if (luna::frame(QStringLiteral("combo-button"), 0, 4).isNull())
            return false;
        const QRect r = box->rect;
        const bool enabled = box->state & State_Enabled;
        painter->fillRect(r, enabled ? editBorder : comboDisabledBorder);
        painter->fillRect(r.adjusted(1, 1, -1, -1),
                          enabled ? box->palette.brush(QPalette::Base) : comboDisabledFill);
        const QRect field = subControlRect(CC_ComboBox, box, SC_ComboBoxEditField, nullptr);
        if (!enabled && !box->editable)
            painter->fillRect(field.adjusted(-1, -1, 1, 1), box->palette.brush(QPalette::Window));
        int index = 0;
        if (!enabled)
            index = 3;
        else if (box->state & State_On)
            index = 0;
        else if (box->state & State_Sunken && box->activeSubControls & SC_ComboBoxArrow)
            index = 2;
        else if (box->state & State_MouseOver &&
                 (!box->editable || box->activeSubControls & SC_ComboBoxArrow))
            index = 1;
        const QRect button = subControlRect(CC_ComboBox, box, SC_ComboBoxArrow, nullptr);
        luna::draw(painter, button, QStringLiteral("combo-button"), index, 4, QMargins(3, 3, 3, 3));
        const QImage glyph = luna::frame(QStringLiteral("combo-button-glyph"), index, 4);
        painter->drawImage(button.x() + (button.width() - glyph.width()) / 2,
                           button.y() + (button.height() - glyph.height()) / 2, glyph);
        if (enabled && !box->editable && box->state & State_HasFocus) {
            painter->fillRect(field, box->palette.brush(QPalette::Highlight));
            focusRect(painter, field, box->palette.color(QPalette::Highlight));
        }
        return true;
    }

    // DrawFocusRect: every other pixel of the rectangle's edge, XORed with `with`. Its brush is
    // aligned to the window's origin, not the rectangle's: the dots are where x + y is odd.
    static void xorFocusRect(QPainter *painter, const QRect &r, const QColor &with)
    {
        painter->save();
        painter->setCompositionMode(QPainter::RasterOp_SourceXorDestination);
        dottedEdge(painter, r, with, 0);
        painter->restore();
    }

    // Every other pixel of a rectangle's edge, where x + y in the window is odd, or with `shift`
    // 1 even: Dense4Pattern leaves its origin's pixel out.
    static void dottedEdge(QPainter *painter, const QRect &r, const QColor &color, int shift)
    {
        painter->save();
        painter->setBrush(QBrush(color, Qt::Dense4Pattern));
        painter->setBrushOrigin(shift, 0);
        painter->setPen(Qt::NoPen);
        painter->drawRect(r.left(), r.top(), r.width(), 1);
        painter->drawRect(r.left(), r.bottom(), r.width(), 1);
        painter->drawRect(r.left(), r.top() + 1, 1, r.height() - 2);
        painter->drawRect(r.right(), r.top() + 1, 1, r.height() - 2);
        painter->restore();
    }

    // XP's focus rectangle on a colour: DrawFocusRect's dots alternate with black pixels, the
    // dots the colour inverted, starting with a dot at the top left.
    static void focusRect(QPainter *painter, const QRect &r, const QColor &under)
    {
        const QColor dot(under.rgb() ^ 0xffffff);
        auto pixel = [&](int x, int y) {
            painter->fillRect(x, y, 1, 1,
                              (x - r.x() + y - r.y()) % 2 ? QColor(Qt::black) : dot);
        };
        for (int x = r.left(); x <= r.right(); x++) {
            pixel(x, r.top());
            pixel(x, r.bottom());
        }
        for (int y = r.top() + 1; y < r.bottom(); y++) {
            pixel(r.left(), y);
            pixel(r.right(), y);
        }
    }

    // A drop-down list's text, 1px into its box, in the selection's colours while focused.
    bool comboBoxLabel(const QStyleOptionComboBox *box, QPainter *painter) const
    {
        if (box->editable || box->currentText.isEmpty() ||
            luna::frame(QStringLiteral("combo-button"), 0, 4).isNull())
            return false;
        const QRect field = subControlRect(CC_ComboBox, box, SC_ComboBoxEditField, nullptr);
        const bool enabled = box->state & State_Enabled;
        const QPalette::ColorRole role = enabled && box->state & State_HasFocus
                                             ? QPalette::HighlightedText
                                             : QPalette::Text;
        painter->save();
        painter->setPen(box->palette.color(enabled ? QPalette::Active : QPalette::Disabled, role));
        painter->drawText(field.adjusted(ComboTextX, ComboTextY, 0, 0),
                          Qt::AlignLeft | Qt::AlignTop | Qt::TextSingleLine, box->currentText);
        painter->restore();
        return true;
    }

    // Where a drop-down list's text starts in its box.
    static constexpr int ComboTextX = 1;
    static constexpr int ComboTextY = 1;

    // [ScrollBar]: the smallest thumb, as XP's.
    static constexpr int ScrollThumbMin = 8;

    // A scroll bar's parts as Win32's: square arrow buttons at its ends (halved on a bar
    // shorter than two), and a thumb whose length is the track's share that the page is of the
    // whole range, at least ScrollThumbMin, placed by MulDiv. A disabled bar, or one too short
    // for its thumb, has none.
    QRect scrollBarRect(const QStyleOptionSlider *bar, SubControl sub) const
    {
        const QRect r = bar->rect;
        const bool horizontal = bar->orientation == Qt::Horizontal;
        const int length = horizontal ? r.width() : r.height();
        const int breadth = horizontal ? r.height() : r.width();
        const int arrow = qMin(breadth, length / 2);
        const int track = length - 2 * arrow;
        const qint64 range = qint64(bar->maximum) - bar->minimum;
        int thumb = 0;
        int position = 0;
        if (bar->state & State_Enabled) {
            thumb = bar->pageStep > 0
                        ? qMax(ScrollThumbMin, mulDiv(track, bar->pageStep, range + bar->pageStep))
                        : breadth;
            if (thumb > track) {
                thumb = 0;
            } else if (range > 0) {
                qint64 value = qint64(bar->sliderPosition) - bar->minimum;
                if (bar->upsideDown)
                    value = range - value;
                position = mulDiv(track - thumb, value, range);
            }
        }
        int start = 0;
        int end = 0;
        switch (sub) {
        case SC_ScrollBarSubLine:
            end = arrow;
            break;
        case SC_ScrollBarAddLine:
            start = length - arrow;
            end = length;
            break;
        case SC_ScrollBarGroove:
            start = arrow;
            end = length - arrow;
            break;
        case SC_ScrollBarSubPage:
            start = arrow;
            end = arrow + position;
            break;
        case SC_ScrollBarAddPage:
            start = arrow + position + thumb;
            end = length - arrow;
            break;
        case SC_ScrollBarSlider:
            if (!thumb)
                return {};
            start = arrow + position;
            end = start + thumb;
            break;
        default:
            return {};
        }
        const QRect part = horizontal ? QRect(r.x() + start, r.y(), end - start, breadth)
                                      : QRect(r.x(), r.y() + start, breadth, end - start);
        return visualRect(bar->direction, r, part);
    }

    // [ScrollBar]: arrow buttons, 16 frames of 17x17 (up, down, left, right, each normal, hot,
    // pressed, disabled) within SizingMargins 5, their 9x9 glyphs (the same frames) centred on
    // them; the shaft, 4 frames in the same states, stretched along its length; the thumb, 4
    // frames of 15x22 (or 22x15) within SizingMargins 5, with its 8x8 gripper centred,
    // rounded down, inside its ContentMargins of 4 at each end, where there is more room than
    // it takes (a 17px thumb has it, a 16px one not).
    bool scrollBar(const QStyleOptionSlider *bar, QPainter *painter) const
    {
        if (luna::frame(QStringLiteral("scroll-arrows"), 0, 16).isNull())
            return false;
        const bool horizontal = bar->orientation == Qt::Horizontal;
        const bool enabled = bar->state & State_Enabled;
        auto state = [&](SubControl sub) {
            if (!enabled)
                return 3;
            if (bar->activeSubControls & sub) {
                if (bar->state & State_Sunken)
                    return 2;
                if (bar->state & State_MouseOver)
                    return 1;
            }
            return 0;
        };
        const QString axis = horizontal ? QStringLiteral("horizontal") : QStringLiteral("vertical");
        for (SubControl page : {SC_ScrollBarSubPage, SC_ScrollBarAddPage}) {
            luna::draw(painter, scrollBarRect(bar, page), QStringLiteral("scroll-shaft-") + axis,
                       state(page) == 1 ? 0 : state(page), 4,
                       horizontal ? QMargins(0, 1, 0, 1) : QMargins(1, 0, 1, 0));
        }
        // Up and down, or left and right: right to left on a mirrored horizontal bar.
        const bool mirrored = horizontal && bar->direction == Qt::RightToLeft;
        const int first = horizontal ? (mirrored ? 3 : 2) : 0;
        const int last = horizontal ? (mirrored ? 2 : 3) : 1;
        for (auto [sub, arrow] : {std::pair{SC_ScrollBarSubLine, first},
                                  std::pair{SC_ScrollBarAddLine, last}}) {
            const QRect r = scrollBarRect(bar, sub);
            const int index = arrow * 4 + state(sub);
            luna::draw(painter, r, QStringLiteral("scroll-arrows"), index, 16,
                       QMargins(5, 5, 5, 5));
            const QImage glyph = luna::frame(QStringLiteral("scroll-arrow-glyphs"), index, 16);
            painter->drawImage(r.x() + (r.width() - glyph.width()) / 2,
                               r.y() + (r.height() - glyph.height()) / 2, glyph);
        }
        const QRect thumb = scrollBarRect(bar, SC_ScrollBarSlider);
        if (thumb.isEmpty())
            return true;
        const int index = state(SC_ScrollBarSlider);
        luna::draw(painter, thumb, QStringLiteral("scroll-thumb-") + axis, index, 4,
                   QMargins(5, 5, 5, 5));
        const QImage gripper = luna::frame(QStringLiteral("scroll-gripper-") + axis, index, 4);
        const QRect content = horizontal ? thumb.adjusted(4, 0, -4, 0) : thumb.adjusted(0, 4, 0, -4);
        if (horizontal ? content.width() > gripper.width() : content.height() > gripper.height())
            painter->drawImage(content.x() + (content.width() - gripper.width()) / 2,
                               content.y() + (content.height() - gripper.height()) / 2, gripper);
        return true;
    }

    // [Progress]: the track, 9x19 (or 19x9) within SizingMargins 4, 4, 3, 3 (3, 3, 4, 4), tiled,
    // and its chunks, beside the Windows style's label when the text is shown.
    bool progressBar(const QStyleOptionProgressBar *bar, QPainter *painter,
                     const QWidget *widget) const
    {
        const bool horizontal = bar->state & State_Horizontal;
        QStyleOptionProgressBar part(*bar);
        part.rect = proxy()->subElementRect(SE_ProgressBarGroove, bar, widget);
        if (!luna::draw(painter, part.rect,
                        horizontal ? QStringLiteral("progress-track-horizontal")
                                   : QStringLiteral("progress-track-vertical"),
                        0, 1, horizontal ? QMargins(4, 3, 4, 3) : QMargins(3, 4, 3, 4), true))
            return false;
        if (!progressChunks(&part, painter))
            proxy()->drawControl(CE_ProgressBarContents, &part, painter, widget);
        if (bar->textVisible) {
            part.rect = proxy()->subElementRect(SE_ProgressBarLabel, bar, widget);
            proxy()->drawControl(CE_ProgressBarLabel, &part, painter, widget);
        }
        return true;
    }

    // [Progress]: chunks of 6 (ProgressChunkSize), 2 apart (ProgressSpaceSize), 4px in from the
    // track's start and 3px from its sides, running to 1px from its end. XP fills whole chunks:
    // the position's share of the whole bar's length (MulDiv), rounded up to a chunk, cut at
    // the end. A vertical bar fills from the bottom. A busy bar (no range) is the Windows
    // style's.
    bool progressChunks(const QStyleOptionProgressBar *bar, QPainter *painter) const
    {
        const bool horizontal = bar->state & State_Horizontal;
        const QString name = horizontal ? QStringLiteral("progress-chunk-horizontal")
                                        : QStringLiteral("progress-chunk-vertical");
        if (bar->minimum >= bar->maximum || luna::frame(name, 0, 1).isNull())
            return false;
        bool reverse = !horizontal || bar->direction == Qt::RightToLeft;
        if (bar->invertedAppearance)
            reverse = !reverse;
        const QRect inside = horizontal ? bar->rect.adjusted(reverse ? 1 : 4, 3, reverse ? -4 : -1, -3)
                                        : bar->rect.adjusted(3, reverse ? 1 : 4, -3, reverse ? -4 : -1);
        const int length = horizontal ? inside.width() : inside.height();
        const qint64 value = qBound(qint64(bar->minimum), qint64(bar->progress), qint64(bar->maximum));
        const int filled = mulDiv(horizontal ? bar->rect.width() : bar->rect.height(), value - bar->minimum, qint64(bar->maximum) - bar->minimum);
        const int end = qMin(length, (filled + ChunkStep - 1) / ChunkStep * ChunkStep);
        for (int at = 0; at < end; at += ChunkStep) {
            const int size = qMin(ChunkSize, end - at);
            QRect chunk;
            if (horizontal)
                chunk = QRect(reverse ? inside.right() + 1 - at - size : inside.x() + at, inside.y(),
                              size, inside.height());
            else
                chunk = QRect(inside.x(), reverse ? inside.bottom() + 1 - at - size : inside.y() + at,
                              inside.width(), size);
            // 10x12 (or 12x10) within SizingMargins 0, 0, 6, 5 (6, 5, 0, 0), tiled.
            luna::draw(painter, chunk, name, 0, 1,
                       horizontal ? QMargins(0, 6, 0, 5) : QMargins(6, 0, 5, 0), true);
        }
        return true;
    }

    static constexpr int ChunkSize = 6;
    static constexpr int ChunkStep = 8;

    // An edit with an up-down control inside its right edge (UDS_ALIGNRIGHT), as XP's dialogs
    // use: a 1px border, the buttons SM_CXVSCROLL wide inside it, each half the height, rounded
    // down. The edit gets the rest.
    QRect spinBoxRect(const QStyleOptionSpinBox *box, SubControl sub) const
    {
        const int border = box->frame ? 1 : 0;
        const QRect r = box->rect;
        const QRect in = r.adjusted(border, border, -border, -border);
        const bool buttons = box->buttonSymbols != QAbstractSpinBox::NoButtons;
        const int width = buttons ? ComboButtonWidth : 0;
        const int height = in.height() / 2;
        QRect part;
        switch (sub) {
        case SC_SpinBoxFrame:
            return r;
        case SC_SpinBoxUp:
            part = QRect(in.right() + 1 - width, in.y(), width, height);
            break;
        case SC_SpinBoxDown:
            part = QRect(in.right() + 1 - width, in.bottom() + 1 - height, width, height);
            break;
        case SC_SpinBoxEditField:
            part = in.adjusted(0, 0, -width, 0);
            break;
        default:
            return {};
        }
        return visualRect(box->direction, r, part);
    }

    // [Spin.Up], stretched, and [Spin.Down], tiled: 4 frames of 15x16 (normal, hot, pressed,
    // disabled) within SizingMargins 4, their 7x6 glyphs (the same frames) centred, rounded
    // down. At an odd height the window's colour shows between them. XP's buttons look the same
    // at the range's ends, and disabled the edit is the window's colour in the same border.
    bool spinBox(const QStyleOptionSpinBox *box, QPainter *painter) const
    {
        if (luna::frame(QStringLiteral("spin-up"), 0, 4).isNull())
            return false;
        const bool enabled = box->state & State_Enabled;
        const QBrush window = box->palette.brush(QPalette::Window);
        if (box->frame)
            painter->fillRect(box->rect, editBorder);
        painter->fillRect(box->frame ? box->rect.adjusted(1, 1, -1, -1) : box->rect,
                          enabled ? box->palette.brush(QPalette::Base) : window);
        if (box->buttonSymbols == QAbstractSpinBox::NoButtons)
            return true;
        const QRect up = spinBoxRect(box, SC_SpinBoxUp);
        const QRect down = spinBoxRect(box, SC_SpinBoxDown);
        painter->fillRect(up.united(down), window);
        for (auto [sub, r, name] : {std::tuple{SC_SpinBoxUp, up, QStringLiteral("spin-up")},
                                    std::tuple{SC_SpinBoxDown, down, QStringLiteral("spin-down")}}) {
            int index = 0;
            if (!enabled)
                index = 3;
            else if (box->activeSubControls & sub)
                index = box->state & State_Sunken ? 2 : box->state & State_MouseOver ? 1 : 0;
            luna::draw(painter, r, name, index, 4, QMargins(4, 4, 4, 4), sub == SC_SpinBoxDown);
            const QImage glyph = luna::frame(name + QStringLiteral("-glyph"), index, 4);
            painter->drawImage(r.x() + (r.width() - glyph.width()) / 2,
                               r.y() + (r.height() - glyph.height()) / 2, glyph);
        }
        return true;
    }

    // A trackbar's thumb, along the bar and across it, and how far the channel's ends are from
    // the bar's.
    static constexpr int SliderBreadth = 11;
    static constexpr int SliderLength = 22;
    static constexpr int SliderChannelX = 8;

    static bool lunaSliders()
    {
        return !luna::frame(QStringLiteral("slider-track"), 0, 1).isNull();
    }

    // Where the thumb starts across the bar: below the ticks above it (or right of those left).
    static int sliderThumbY(const QStyleOptionSlider *bar)
    {
        return bar->tickPosition & QSlider::TicksAbove ? 10 : 2;
    }

    // How far along the bar the thumb is at a value, from the channel's start (MulDiv).
    static int sliderPosition(const QStyleOptionSlider *bar, qint64 value)
    {
        const int length = bar->orientation == Qt::Horizontal ? bar->rect.width()
                                                              : bar->rect.height();
        const int span = qMax(0, length - 2 * SliderChannelX - SliderBreadth);
        const qint64 range = qint64(bar->maximum) - bar->minimum;
        value -= bar->minimum;
        return mulDiv(span, bar->upsideDown ? range - value : value, range);
    }

    // A trackbar's parts as Win32's (TBM_GETTHUMBRECT, TBM_GETCHANNELRECT), placed from the
    // bar's top or left, however thick it is: the thumb, and the 4px channel, through the
    // middle of the thumb less its point.
    static QRect sliderRect(const QStyleOptionSlider *bar, SubControl sub)
    {
        const QRect r = bar->rect;
        const bool horizontal = bar->orientation == Qt::Horizontal;
        int along, length, across, thickness;
        if (sub == SC_SliderHandle) {
            along = SliderChannelX + sliderPosition(bar, bar->sliderPosition);
            length = SliderBreadth;
            across = sliderThumbY(bar);
            thickness = SliderLength;
        } else {
            along = SliderChannelX;
            length = (horizontal ? r.width() : r.height()) - 2 * SliderChannelX;
            across = sliderThumbY(bar) + (bar->tickPosition == QSlider::TicksBelow   ? 8
                                          : bar->tickPosition == QSlider::TicksAbove ? 10
                                                                                     : 9);
            thickness = 4;
        }
        return horizontal ? QRect(r.x() + along, r.y() + across, length, thickness)
                          : QRect(r.x() + across, r.y() + along, thickness, length);
    }

    // [TrackBar]: the channel ([TrackBar.Track], 5x5 within SizingMargins 2, stretched); the
    // ticks, 1px away from the thumb and 3px long, 4px at the range's ends, at the middle of
    // the thumb's places; and the thumb, 5 frames (normal, hot, pressed, focused, disabled):
    // pointing at the ticks, 11x21 at its true size, or with ticks on both sides or none, a
    // box tiled within SizingMargins 3, 4, 3, 4.
    bool slider(const QStyleOptionSlider *bar, QPainter *painter, const QWidget *widget) const
    {
        if (!lunaSliders())
            return false;
        const bool horizontal = bar->orientation == Qt::Horizontal;
        const QRect thumb = sliderRect(bar, SC_SliderHandle);
        if (bar->subControls & SC_SliderGroove)
            luna::draw(painter, sliderRect(bar, SC_SliderGroove), QStringLiteral("slider-track"),
                       0, 1, QMargins(2, 2, 2, 2));
        if (bar->subControls & SC_SliderTickmarks && bar->tickPosition != QSlider::NoTicks) {
            const int before = sliderThumbY(bar) - 1;
            const int after = sliderThumbY(bar) + SliderLength + 1;
            auto tick = [&](qint64 value, int size) {
                const int at = SliderChannelX + sliderPosition(bar, value) + SliderBreadth / 2;
                auto line = [&](int across) {
                    painter->fillRect(horizontal ? QRect(bar->rect.x() + at,
                                                         bar->rect.y() + across, 1, size)
                                                 : QRect(bar->rect.x() + across,
                                                         bar->rect.y() + at, size, 1),
                                      sliderTick);
                };
                if (bar->tickPosition & QSlider::TicksAbove)
                    line(before - size);
                if (bar->tickPosition & QSlider::TicksBelow)
                    line(after);
            };
            // Without an interval, a single step, or a page if those are under 3px apart, as
            // Qt's styles.
            const qint64 range = qint64(bar->maximum) - bar->minimum;
            const int span = qMax(1, sliderRect(bar, SC_SliderGroove).width() +
                                         sliderRect(bar, SC_SliderGroove).height() - 4 -
                                         SliderBreadth);
            qint64 interval = bar->tickInterval;
            if (interval <= 0)
                interval = mulDiv(span, bar->singleStep, range) < 3 ? bar->pageStep
                                                                    : bar->singleStep;
            // No closer than a pixel.
            interval = qMax(qMax(interval, qint64(1)), range / span);
            tick(bar->minimum, 4);
            for (qint64 value = bar->minimum + interval; value < bar->maximum; value += interval)
                tick(value, 3);
            tick(bar->maximum, 4);
        }
        if (bar->subControls & SC_SliderHandle) {
            int index = 0;
            if (!(bar->state & State_Enabled))
                index = 4;
            else if (bar->activeSubControls & SC_SliderHandle && bar->state & State_Sunken)
                index = 2;
            else if (bar->activeSubControls & SC_SliderHandle && bar->state & State_MouseOver)
                index = 1;
            else if (bar->state & State_HasFocus)
                index = 3;
            if (bar->tickPosition == QSlider::TicksAbove ||
                bar->tickPosition == QSlider::TicksBelow) {
                const bool below = bar->tickPosition == QSlider::TicksBelow;
                painter->drawImage(thumb.topLeft(),
                                   luna::frame(horizontal ? below ? QStringLiteral("slider-down")
                                                                  : QStringLiteral("slider-up")
                                               : below ? QStringLiteral("slider-right")
                                                       : QStringLiteral("slider-left"),
                                               index, 5));
            } else {
                luna::draw(painter, thumb,
                           horizontal ? QStringLiteral("slider-horizontal")
                                      : QStringLiteral("slider-vertical"),
                           index, 5, QMargins(3, 3, 4, 4), true);
            }
        }
        if (bar->state & State_HasFocus) {
            QStyleOptionFocusRect focus;
            focus.QStyleOption::operator=(*bar);
            proxy()->drawPrimitive(PE_FrameFocusRect, &focus, painter, widget);
        }
        return true;
    }

    // [Tab]: a tab control's tabs, when the bitmaps are there.
    static bool lunaTabs()
    {
        return !luna::frame(QStringLiteral("tab"), 0, 5).isNull();
    }

    // The side of the pane the tabs are on. XP draws a tab control's tabs elsewhere than on top
    // from the same bitmaps, not turned (and on the left and right without their text), so those
    // here are the top's, turned.
    static luna::Side tabSide(QTabBar::Shape shape)
    {
        switch (shape) {
        case QTabBar::RoundedSouth:
        case QTabBar::TriangularSouth:
            return luna::Side::Bottom;
        case QTabBar::RoundedWest:
        case QTabBar::TriangularWest:
            return luna::Side::Left;
        case QTabBar::RoundedEast:
        case QTabBar::TriangularEast:
            return luna::Side::Right;
        default:
            return luna::Side::Top;
        }
    }

    static bool sideways(QTabBar::Shape shape)
    {
        const luna::Side side = tabSide(shape);
        return side == luna::Side::Left || side == luna::Side::Right;
    }

    // The selected tab grows by this much on every side, over its neighbours and the pane's edge.
    static constexpr int TabGrow = 2;
    // The pane's shadow, past its right and bottom lines: tabs on those sides cover it.
    static constexpr int TabPaneShadow = 2;

    // How far the pane reaches under the tab bar: its line lies along the tabs, under the
    // selected one.
    static int tabOverlap(QTabBar::Shape shape)
    {
        const luna::Side side = tabSide(shape);
        return side == luna::Side::Bottom || side == luna::Side::Right ? TabGrow + TabPaneShadow
                                                                       : TabGrow;
    }

    // A tab control's display area: 4px in from the pane's rect, 2px where tabs are on top or
    // on the left.
    static QRect tabContents(const QRect &pane, QTabBar::Shape shape)
    {
        const luna::Side side = tabSide(shape);
        return pane.adjusted(side == luna::Side::Left ? 2 : 4, side == luna::Side::Top ? 2 : 4, -4,
                             -4);
    }

    // A tab's item rect, as TCM_GETITEMRECT's: the tab bar gives each tab room to grow into
    // when selected, on both sides across the bar and along it beside the first and the last.
    static QRect tabItem(const QStyleOptionTab *tab)
    {
        const bool only = tab->position == QStyleOptionTab::OnlyOneTab;
        const int before = only || tab->position == QStyleOptionTab::Beginning ? TabGrow : 0;
        const int after = only || tab->position == QStyleOptionTab::End ? TabGrow : 0;
        return sideways(tab->shape) ? tab->rect.adjusted(TabGrow, before, -TabGrow, -after)
                                    : tab->rect.adjusted(before, TabGrow, -after, -TabGrow);
    }

    // From the text's coordinates to the tab bar's: on the left the text runs up and on the
    // right down, from the tab's corner, as the common style turns it.
    static QTransform tabTurn(const QStyleOptionTab *tab)
    {
        const QRect &r = tab->rect;
        switch (tabSide(tab->shape)) {
        case luna::Side::Left:
            return QTransform::fromTranslate(r.x(), r.y() + r.height()).rotate(-90);
        case luna::Side::Right:
            return QTransform::fromTranslate(r.x() + r.width(), r.y()).rotate(90);
        default:
            return {};
        }
    }

    // A tab's text, in its own coordinates (tabTurn): centred along its item rect, its line 3px
    // from the item's outer edge (4px in the thicker tabs on the left and right), and 2px
    // further out on the selected tab.
    static QRect tabText(const QStyleOptionTab *tab)
    {
        const QRect item = tabTurn(tab).inverted().mapRect(tabItem(tab));
        const int out = (sideways(tab->shape) ? 4 : 3) - (tab->state & State_Selected ? 2 : 0);
        const int height = tab->fontMetrics.height();
        const int top =
            tabSide(tab->shape) == luna::Side::Bottom ? item.height() - out - height : out;
        return {item.x() + 6, item.y() + top, item.width() - 12, height};
    }

    // [Tab.TabItem]: 5 frames of 18x18 (normal, hot, selected, disabled, focused) within
    // SizingMargins 6. The selected tab is its item rect grown by TabGrow. The first tab is
    // drawn from [Tab.TabItemLeftEdge]'s bitmap (selected, its bottom-left pixel is the pane's
    // edge), the last, unless selected, from [Tab.TabItemRightEdge]'s (its right edge 1px
    // further in). A whole disabled tab control draws its tabs as an enabled one's: the
    // disabled frame is for a disabled tab.
    bool tabShape(const QStyleOptionTab *tab, QPainter *painter, const QWidget *widget) const
    {
        if (!lunaTabs())
            return false;
        const bool selected = tab->state & State_Selected;
        QString name = QStringLiteral("tab");
        if (tab->position == QStyleOptionTab::Beginning)
            name = QStringLiteral("tab-left");
        else if (tab->position == QStyleOptionTab::End && !selected)
            name = QStringLiteral("tab-right");
        int index = 0;
        if (selected)
            index = 2;
        else if (!(tab->state & State_Enabled) && (!widget || widget->isEnabled()))
            index = 3;
        else if (tab->state & State_MouseOver)
            index = 1;
        const QRect item = tabItem(tab);
        return luna::draw(painter,
                          selected ? item.adjusted(-TabGrow, -TabGrow, TabGrow, TabGrow) : item,
                          name, index, 5, QMargins(6, 6, 6, 6), false, tabSide(tab->shape));
    }

    // A tab's text, in the window's text colour, as on a disabled tab control's tabs; a disabled
    // tab's in the disabled one.
    bool tabLabel(const QStyleOptionTab *tab, QPainter *painter, const QWidget *widget) const
    {
        if (!lunaTabs() || !tab->icon.isNull())
            return false;
        int flags = Qt::AlignHCenter | Qt::AlignTop | Qt::TextSingleLine | Qt::TextShowMnemonic;
        if (!proxy()->styleHint(SH_UnderlineShortcut, tab, widget))
            flags |= Qt::TextHideMnemonic;
        const bool disabledTab = !(tab->state & State_Enabled) && (!widget || widget->isEnabled());
        painter->save();
        painter->setPen(tab->palette.color(disabledTab ? QPalette::Disabled : QPalette::Active,
                                           QPalette::WindowText));
        // The item's length, as the text may be longer than its share.
        const QRect text = tabText(tab).adjusted(-6, 0, 6, 0);
        const QRect item = tabItem(tab);
        if (sideways(tab->shape)) {
            // Drawn upright, then turned, so its glyphs stay hinted.
            QImage line(text.size(), QImage::Format_ARGB32_Premultiplied);
            line.fill(Qt::transparent);
            QPainter upright(&line);
            upright.setFont(painter->font());
            upright.setPen(painter->pen());
            upright.drawText(line.rect(), flags, tab->text);
            upright.end();
            const QTransform turn = tabTurn(tab);
            const int angle = tabSide(tab->shape) == luna::Side::Left ? -90 : 90;
            painter->drawImage(turn.mapRect(text).topLeft(),
                               line.transformed(QTransform().rotate(angle)));
        } else {
            painter->drawText(text, flags, tab->text);
        }
        painter->restore();
        // The focused tab's focus rectangle: its item rect, 1px in, XORed with the button
        // face's colour.
        if (tab->state & State_HasFocus &&
            (proxy()->styleHint(SH_UnderlineShortcut, tab, widget) ||
             tab->state & State_KeyboardFocusChange))
            xorFocusRect(painter, item.adjusted(1, 1, -1, -1),
                         tab->palette.color(QPalette::Active, QPalette::Button));
        return true;
    }

    // [Tab.Pane]: 48x48 within SizingMargins 2, 4, 2, 4, stretched; the page's background
    // ([Tab.Body], 10x600, at its true size) repeated from the contents' top-left corner, as a
    // property sheet's page draws it.
    bool tabPane(const QStyleOptionTabWidgetFrame *frame, QPainter *painter) const
    {
        if (!lunaTabs() ||
            !luna::draw(painter, frame->rect, QStringLiteral("tab-pane"), 0, 1,
                        QMargins(2, 2, 4, 4)))
            return false;
        luna::draw(painter, tabContents(frame->rect, frame->shape), QStringLiteral("tab-body"), 0,
                   1, {}, true);
        return true;
    }

    bool groupBox(const QStyleOptionGroupBox *box, QPainter *painter, const QWidget *widget) const
    {
        const QRect frame = subControlRect(CC_GroupBox, box, SC_GroupBoxFrame, widget);
        const QRect label = subControlRect(CC_GroupBox, box, SC_GroupBoxLabel, widget);
        painter->save();
        if (label.isValid()) {
            QRegion region(box->rect);
            region -= QRect(box->rect.x() + GroupBoxLabelX - 2, box->rect.y(),
                            label.width() + 4, label.height());
            painter->setClipRegion(region);
        }
        // [Button.GroupBox]: 22x20, SizingMargins 4, its middle transparent.
        const bool drawn = luna::draw(painter, frame, QStringLiteral("group-box"), 0, 1,
                                      QMargins(4, 4, 4, 4));
        painter->restore();
        if (!drawn)
            return false;
        if (label.isValid()) {
            int flags = Qt::AlignLeft | Qt::AlignTop | Qt::TextShowMnemonic;
            if (!proxy()->styleHint(SH_UnderlineShortcut, box, widget))
                flags |= Qt::TextHideMnemonic;
            painter->save();
            painter->setPen(box->state & State_Enabled ? QColor::fromRgba(groupBoxText)
                                                       : buttonDisabledText);
            painter->drawText(label, flags, box->text);
            painter->restore();
        }
        return true;
    }

    // XP's flat menus (SPI_GETFLATMENU), measured on Notepad's (scene qt-menu): a 1px border
    // (COLOR_BTNSHADOW) and 2px of COLOR_MENU inside it; items 17px tall, their text 1px down
    // and 17px in; shortcuts in a column 8px after the widest label, 19px from the right, or
    // without any shortcut, the right edge 21px after the widest label; separators 9px tall,
    // the line 3px down and 1px in from each side.
    static constexpr int MenuFrame = 3;
    static constexpr int MenuItemHeight = 17;
    static constexpr int MenuTextX = 17;
    static constexpr int MenuTextY = 1;
    static constexpr int MenuShortcutGap = 8;
    static constexpr int MenuShortcutRight = 19;
    static constexpr int MenuRight = 21;
    static constexpr int MenuSeparatorHeight = 9;
    static constexpr int MenuSeparatorY = 3;
    // The menu bar's items: 19px tall, the text 6px in from each side and 2px down.
    static constexpr int MenuBarItemHeight = 19;
    static constexpr int MenuBarItemHMargin = 6;
    static constexpr int MenuBarItemTextY = 2;

    // The border, the background and the shadow, in the menu's rect less the shadow's room.
    static void menuPanel(const QStyleOption *option, QPainter *painter)
    {
        const QRect r = option->rect.adjusted(0, 0, -ShadowSize, -ShadowSize);
        painter->fillRect(r, option->palette.base());
        painter->save();
        painter->setPen(option->palette.color(QPalette::Dark));
        painter->setBrush(Qt::NoBrush);
        painter->drawRect(r.adjusted(0, 0, -1, -1));
        painter->restore();
        dropShadow(painter, r);
    }

    // XP's menu shadow (kShadow*), past the right and bottom edges of R.
    static void dropShadow(QPainter *painter, const QRect &r)
    {
        auto shade = [&](int x, int y, int alpha) {
            if (alpha > 0)
                painter->fillRect(x, y, 1, 1, QColor(0, 0, 0, alpha));
        };
        const int right = r.right() + 1, bottom = r.bottom() + 1;
        for (int y = r.top() + ShadowSize; y < bottom; ++y) {
            const int row = y - r.top() - ShadowSize;
            for (int c = 0; c < ShadowSize; ++c)
                shade(right + c, y, row < ShadowSize ? kShadowStart[row][c] : kShadowEdge[c]);
        }
        for (int x = r.left() + ShadowSize; x < right; ++x) {
            const int col = x - r.left() - ShadowSize;
            for (int c = 0; c < ShadowSize; ++c)
                shade(x, bottom + c, col < ShadowSize ? kShadowStart[col][c] : kShadowEdge[c]);
        }
        for (int row = 0; row < ShadowSize; ++row) {
            for (int c = 0; c < ShadowSize; ++c)
                shade(right + c, bottom + row, kShadowCorner[row][c]);
        }
    }

    // Whether a menu shows a shortcut on any item, which widens it by the shortcut column.
    static bool menuHasShortcuts(const QWidget *widget)
    {
        auto menu = qobject_cast<const QMenu *>(widget);
        if (!menu)
            return false;
        for (const QAction *action : menu->actions()) {
            if (action->isVisible() && !action->isSeparator() &&
                (action->text().contains(u'\t') || !action->shortcut().isEmpty()))
                return true;
        }
        return false;
    }

    // The column before the text: for check marks, or icons as wide as the widest.
    static int menuCheckColumn(const QStyleOptionMenuItem *item)
    {
        return qMax(MenuTextX, item->maxIconWidth);
    }

    // QMenu adds the widest shortcut to the widest item, so only the gap before it is here.
    static QSize menuItemSize(const QStyleOptionMenuItem *item, const QSize &contents,
                              const QWidget *widget)
    {
        if (item->menuItemType == QStyleOptionMenuItem::Separator)
            return {MenuTextX, MenuSeparatorHeight};
        int width = menuCheckColumn(item) + contents.width() + MenuRight;
        if (menuHasShortcuts(widget))
            width += MenuShortcutGap + MenuShortcutRight - MenuRight;
        if (item->menuItemType == QStyleOptionMenuItem::DefaultItem) {
            QFont bold = item->font;
            bold.setBold(true);
            width += QFontMetrics(bold).horizontalAdvance(item->text.section(u'\t', 0, 0)) -
                     item->fontMetrics.horizontalAdvance(item->text.section(u'\t', 0, 0));
        }
        return {width, qMax(MenuItemHeight, contents.height() + 1)};
    }

    void menuItem(const QStyleOptionMenuItem *item, QPainter *painter, const QWidget *widget) const
    {
        const QRect r = item->rect;
        if (item->menuItemType == QStyleOptionMenuItem::Separator) {
            painter->fillRect(QRect(r.left() + 1, r.top() + MenuSeparatorY, r.width() - 2, 1),
                              item->palette.color(QPalette::Dark));
            return;
        }
        if (item->menuItemType == QStyleOptionMenuItem::EmptyArea)
            return;
        const bool enabled = item->state & State_Enabled;
        const bool selected = item->state & State_Selected;
        // COLOR_MENUHILIGHT; a disabled item keeps COLOR_GRAYTEXT on it.
        if (selected)
            painter->fillRect(r, item->palette.highlight());
        const QColor text = !enabled  ? item->palette.color(QPalette::Disabled, QPalette::Text)
                            : selected ? item->palette.color(QPalette::HighlightedText)
                                       : item->palette.color(QPalette::Text);
        const int column = menuCheckColumn(item);
        const QRect check(r.left(), r.top(), column, r.height());
        if (!item->icon.isNull()) {
            const int size = proxy()->pixelMetric(PM_SmallIconSize, item, widget);
            const QIcon::Mode mode = !enabled ? QIcon::Disabled
                                     : selected ? QIcon::Active
                                                : QIcon::Normal;
            const QPixmap pixmap =
                item->icon.pixmap(QSize(size, size), painter->device()->devicePixelRatio(), mode,
                                  item->checked ? QIcon::On : QIcon::Off);
            QRect icon(QPoint(), pixmap.deviceIndependentSize().toSize());
            icon.moveCenter(check.center());
            painter->drawPixmap(icon.topLeft(), pixmap);
        } else if (item->checkType != QStyleOptionMenuItem::NotCheckable && item->checked) {
            QStyleOptionMenuItem mark = *item;
            mark.rect = check;
            mark.state = enabled ? State_Enabled : State_None;
            if (selected)
                mark.state |= State_On | State_Selected;
            mark.palette.setColor(QPalette::ButtonText, text);
            mark.palette.setColor(QPalette::HighlightedText, text);
            proxy()->drawPrimitive(PE_IndicatorMenuCheckMark, &mark, painter, widget);
        }
        int flags = Qt::AlignLeft | Qt::AlignTop | Qt::TextShowMnemonic | Qt::TextDontClip |
                    Qt::TextSingleLine;
        if (!proxy()->styleHint(SH_UnderlineShortcut, item, widget))
            flags |= Qt::TextHideMnemonic;
        const int fontHeight = item->fontMetrics.height();
        const int textY = r.top() + MenuTextY + (r.height() - MenuItemHeight) / 2;
        const QString label = item->text.section(u'\t', 0, 0);
        const QString shortcut = item->text.section(u'\t', 1);
        painter->save();
        painter->setPen(text);
        QFont font = item->font;
        if (item->menuItemType == QStyleOptionMenuItem::DefaultItem)
            font.setBold(true);
        painter->setFont(font);
        painter->drawText(QRect(r.left() + column, textY, r.width() - column, fontHeight), flags,
                          label);
        painter->setFont(item->font);
        if (!shortcut.isEmpty()) {
            const int x = r.right() + 1 - MenuShortcutRight - item->reservedShortcutWidth;
            painter->drawText(QRect(x, textY, item->reservedShortcutWidth, fontHeight), flags,
                              shortcut);
        }
        painter->restore();
        if (item->menuItemType == QStyleOptionMenuItem::SubMenu) {
            // A right arrow at the right, in the shortcuts' margin.
            const int dim = (r.height() - 4) / 2;
            QStyleOptionMenuItem arrow = *item;
            arrow.rect = QRect(r.right() + 1 - MenuShortcutRight + (MenuShortcutRight - dim) / 2,
                               r.top() + (r.height() - dim) / 2, dim, dim);
            arrow.state = enabled ? State_Enabled : State_None;
            arrow.palette.setColor(QPalette::ButtonText, text);
            proxy()->drawPrimitive(PE_IndicatorArrowRight, &arrow, painter, widget);
        }
    }

    static void viewFrame(const QStyleOption *option, QPainter *painter, const QWidget *widget)
    {
        // A tree view's inner line stays white when it's disabled.
        auto tree = qobject_cast<const QTreeView *>(widget);
        const QBrush inner = tree && tree->rootIsDecorated()
                                 ? option->palette.brush(QPalette::Active, QPalette::Base)
                                 : option->palette.brush(QPalette::Base);
        painter->save();
        painter->setBrush(Qt::NoBrush);
        painter->setPen(editBorder);
        painter->drawRect(option->rect.adjusted(0, 0, -1, -1));
        painter->setPen(inner.color());
        painter->drawRect(option->rect.adjusted(1, 1, -2, -2));
        painter->restore();
    }

    // A header's section ([Header.HeaderItem]: 5 frames of 18x18, normal, hot, pressed ...,
    // tiled within SizingMargins 8, 8, 3, 4): the text 9px in, or ending 6px before its end.
    // Sorted, the text is 12px in, or ends 32px before its end, and the arrow, 9x5, is 9px
    // after the text; pressed, the text moves 1px right and down.
    // Its look and text are the same when disabled.
    static constexpr int HeaderTextLeft = 9;
    static constexpr int HeaderSortedLeft = 12;
    static constexpr int HeaderTextRight = 6;
    static constexpr int HeaderArrowRight = 32;

    bool header(const QStyleOptionHeader *section, QPainter *painter) const
    {
        const QRect r = section->rect;
        const bool enabled = section->state & State_Enabled;
        const int index = !enabled                              ? 0
                          : section->state & State_Sunken    ? 2
                          : section->state & State_MouseOver ? 1
                                                             : 0;
        if (!luna::draw(painter, r, QStringLiteral("header"), index, 5, QMargins(8, 3, 8, 4), true))
            return false;
        const bool sorted = section->sortIndicator != QStyleOptionHeader::None;
        const Qt::Alignment align = visualAlignment(section->direction, section->textAlignment);
        QRect inside = r.adjusted(align & Qt::AlignRight ? HeaderTextRight
                                  : sorted                 ? HeaderSortedLeft
                                                           : HeaderTextLeft,
                                  0,
                                  -(sorted ? HeaderArrowRight : HeaderTextRight), 0);
        painter->save();
        painter->setClipRect(r, Qt::IntersectClip);
        if (!section->icon.isNull()) {
            section->icon.paint(painter, inside.x(), r.y() + (r.height() - ViewIcon) / 2, ViewIcon,
                                ViewIcon);
            inside.setLeft(inside.left() + ViewIcon + TreeIconGap);
        }
        QString text = section->text;
        if (!text.contains(QLatin1Char('\n')))
            text = section->fontMetrics.elidedText(text, Qt::ElideRight, inside.width());
        const QSize size = section->fontMetrics.size(0, text);
        int x = inside.x();
        if (align & Qt::AlignRight)
            x = inside.right() + 1 - size.width();
        else if (align & Qt::AlignHCenter)
            x = qMax(x, r.x() + (r.width() - size.width()) / 2);
        const int shift = index == 2 ? 1 : 0;
        painter->setPen(section->palette.color(QPalette::Active, QPalette::ButtonText));
        painter->drawText(QRect(QPoint(x + shift, r.y() + (r.height() - size.height()) / 2 + shift),
                                size),
                          int(align & Qt::AlignHorizontal_Mask) | Qt::AlignTop | Qt::TextDontClip,
                          text);
        if (sorted) {
            // Qt's SortDown is ascending, for which XP's arrow points up.
            const bool up = section->sortIndicator == QStyleOptionHeader::SortDown;
            const int left = x + size.width() + 9;
            const int top = r.y() + (r.height() - 5) / 2;
            for (int row = 0; row < 5; ++row) {
                const int half = up ? row : 4 - row;
                painter->fillRect(left + 4 - half, top + row, 2 * half + 1, 1,
                                  section->palette.brush(QPalette::Dark));
            }
        }
        painter->restore();
        return true;
    }

    // Tree views (SysTreeView32, a QTreeView whose root is decorated) and list views with a
    // header (SysListView32, one whose root isn't). A tree's levels are 19px apart, its rows
    // 16px tall, its items' icons 3px into their level and labels 3px after them; a list's rows
    // are 1px taller than their text or icon, its icons 4px in, with the label straight after.
    static constexpr int TreeIndent = 19;
    static constexpr int TreeItemX = 3;
    static constexpr int TreeIconGap = 3;
    static constexpr int TreeRowMin = 16;
    static constexpr int ListItemX = 4;
    // The text in its label (the selection), and the ends of a tree's and a list's label.
    static constexpr int LabelTextX = 2;
    static constexpr int TreeLabelRight = 5;
    static constexpr int ListLabelRight = 6;
    static constexpr int ViewIcon = 16;
    static constexpr int ViewCheck = 13;

    static bool listBox(const QAbstractItemView *view)
    {
        auto list = qobject_cast<const QListView *>(view);
        return list && list->viewMode() == QListView::ListMode;
    }

    // Whether a view, or an editor in it, has the focus.
    static bool viewFocused(const QAbstractItemView *view)
    {
        const QWidget *focus = view->window()->focusWidget();
        return view->hasFocus() ||
               (focus && focus->hasFocus() && view->isAncestorOf(focus));
    }

    // The column with the tree's branches, which is the one with icons and labels.
    static bool treeColumn(const QTreeView *tree, const QModelIndex &index)
    {
        const int column = tree->treePosition();
        return column < 0 ? tree->header()->visualIndex(index.column()) == 0
                          : column == index.column();
    }

    // Where a tree's or list's cell puts its parts, left to right.
    struct ViewCell {
        QRect check, icon, label;
        int right;  // the space after the text
    };

    static ViewCell viewCell(const QStyleOptionViewItem *item, const QTreeView *tree)
    {
        const bool decorated = tree->rootIsDecorated();
        const bool first = treeColumn(tree, item->index);
        const QRect r = item->rect;
        ViewCell cell;
        cell.right = decorated && first ? TreeLabelRight : ListLabelRight;
        int x = r.x() + (decorated && first ? TreeItemX : ListItemX);
        if (item->features & QStyleOptionViewItem::HasCheckIndicator) {
            cell.check = QRect(x, r.y() + (r.height() - ViewCheck) / 2, ViewCheck, ViewCheck);
            x += ViewCheck + TreeIconGap;
        }
        if (item->features & QStyleOptionViewItem::HasDecoration) {
            const QSize size = item->decorationSize;
            cell.icon = QRect(QPoint(x, r.y() + (r.height() - size.height()) / 2), size);
            x += size.width() + (decorated ? TreeIconGap : 0);
        }
        cell.label = QRect(QPoint(x, r.y()), r.bottomRight());
        return cell;
    }

    static bool plainText(const QStyleOptionViewItem *item)
    {
        return !(item->features & QStyleOptionViewItem::WrapText) &&
               !item->text.contains(QChar::LineSeparator) &&
               !item->text.contains(QLatin1Char('\n'));
    }

    static QSize viewItemSize(const QStyleOptionViewItem *item, const QTreeView *tree,
                              const QSize &base)
    {
        QStyleOptionViewItem at(*item);
        at.rect = QRect(0, 0, 1, 1);
        const ViewCell cell = viewCell(&at, tree);
        const QSize text = plainText(item) ? item->fontMetrics.size(0, item->text) : base;
        const int icon = cell.icon.height();
        const int height = tree->rootIsDecorated()
                               ? qMax(qMax(TreeRowMin, icon), text.height() + 3) & ~1
                               : qMax(icon, text.height()) + 1;
        return {cell.label.x() + LabelTextX + text.width() + cell.right, height};
    }

    // The selection fills the label alone, or, where rows of several columns are selected, the
    // row from the label on; it's grey while the view hasn't the focus.
    void viewItem(const QStyleOptionViewItem *item, QPainter *painter, const QTreeView *tree) const
    {
        const bool decorated = tree->rootIsDecorated();
        const bool rows = tree->selectionBehavior() == QAbstractItemView::SelectRows;
        const bool wide = rows && item->viewItemPosition != QStyleOptionViewItem::OnlyOne;
        const bool selected = item->state & State_Selected;
        const bool focused = viewFocused(tree);
        // A disabled list view's text stays black.
        const bool enabled = item->state & State_Enabled || (!decorated && !tree->isEnabled());
        const ViewCell cell = viewCell(item, tree);
        const QRect r = item->rect;

        painter->save();
        painter->setClipRect(r, Qt::IntersectClip);
        if (item->backgroundBrush.style() != Qt::NoBrush) {
            painter->setBrushOrigin(r.topLeft());
            painter->fillRect(r, item->backgroundBrush);
        }

        QString text = item->text;
        const QRect room = cell.label.adjusted(LabelTextX, 0, -cell.right, 0);
        const bool plain = plainText(item);
        if (plain)
            text = item->fontMetrics.elidedText(text, item->textElideMode, room.width());
        const int width = plain ? item->fontMetrics.horizontalAdvance(text) : room.width();
        QRect label = cell.label;
        const bool first = treeColumn(tree, item->index);
        if (!first)
            label = r;
        else if (!wide)
            label.setWidth(qMin(label.width(), LabelTextX + width + cell.right));
        label = visualRect(item->direction, r, label);
        if (selected)
            painter->fillRect(label, focused ? item->palette.brush(QPalette::Highlight)
                                             : item->palette.brush(QPalette::Window));

        if (cell.check.isValid()) {
            QStyleOptionViewItem check(*item);
            check.rect = visualRect(item->direction, r, cell.check);
            check.state &= ~(State_HasFocus | State_Sunken | State_MouseOver);
            check.state |= item->checkState == Qt::Checked            ? State_On
                           : item->checkState == Qt::PartiallyChecked ? State_NoChange
                                                                      : State_Off;
            proxy()->drawPrimitive(PE_IndicatorItemViewItemCheck, &check, painter, tree);
        }
        if (cell.icon.isValid()) {
            const QRect at = visualRect(item->direction, r, cell.icon);
            const QIcon::State open = item->state & State_Open ? QIcon::On : QIcon::Off;
            const QIcon::Mode mode = item->state & State_Enabled ? QIcon::Normal : QIcon::Disabled;
            if (selected && focused && !decorated)
                selectedIcon(painter, at, item, open);
            else
                item->icon.paint(painter, at, item->decorationAlignment, mode, open);
        }

        painter->setFont(item->font);
        painter->setPen(!enabled ? item->palette.color(QPalette::Disabled, QPalette::Text)
                        : selected && focused
                            ? item->palette.color(QPalette::HighlightedText)
                            : item->palette.color(QPalette::Active, QPalette::Text));
        const Qt::Alignment align = visualAlignment(item->direction, item->displayAlignment);
        const int height = plain ? item->fontMetrics.height() : room.height();
        const QRect line = visualRect(item->direction, r,
                                      QRect(room.x(), r.y() + (r.height() - height) / 2,
                                            room.width(), height));
        painter->drawText(line,
                          int(align & Qt::AlignHorizontal_Mask) |
                              (plain ? int(Qt::AlignTop) | Qt::TextSingleLine | Qt::TextDontClip
                                     : int(Qt::AlignVCenter) | Qt::TextWordWrap),
                          text);

        // The focus rectangle, on the selection's edge: along a whole row, each cell draws its
        // part of it.
        const QModelIndex current = tree->currentIndex();
        const bool here = rows ? current.row() == item->index.row() &&
                                     current.parent() == item->index.parent()
                               : current == item->index;
        if (focused && here && current.isValid()) {
            QRect edge = label;
            if (wide) {
                const bool begins = item->viewItemPosition == QStyleOptionViewItem::Beginning;
                const bool ends = item->viewItemPosition == QStyleOptionViewItem::End;
                const bool mirrored = item->direction == Qt::RightToLeft;
                edge.adjust((mirrored ? ends : begins) ? 0 : -2, 0,
                            (mirrored ? begins : ends) ? 0 : 2, 0);
            }
            // A selected tree item's has its dots on the other pixels, and black between them.
            if (decorated && selected) {
                const QRgb under = item->palette.color(QPalette::Highlight).rgb();
                dottedEdge(painter, edge, QColor(under ^ 0xffffff), 1);
                dottedEdge(painter, edge, Qt::black, 0);
            } else {
                xorFocusRect(painter, edge, Qt::white);
            }
        }
        painter->restore();
    }

    // A selected icon with every other pixel the selection's colour (ILD_BLEND50).
    static void selectedIcon(QPainter *painter, const QRect &at, const QStyleOptionViewItem *item,
                             QIcon::State open)
    {
        QImage image(at.size(), QImage::Format_ARGB32_Premultiplied);
        image.fill(Qt::transparent);
        QPainter icon(&image);
        item->icon.paint(&icon, image.rect(), item->decorationAlignment, QIcon::Normal, open);
        icon.setCompositionMode(QPainter::CompositionMode_SourceAtop);
        const QColor blend = item->palette.color(QPalette::Highlight);
        for (int y = 0; y < image.height(); ++y) {
            for (int x = y % 2; x < image.width(); x += 2)
                icon.fillRect(x, y, 1, 1, blend);
        }
        icon.end();
        painter->drawImage(at.topLeft(), image);
    }

    // One level of a row's lines, dots on every other pixel from the row's top and from the
    // level's middle, and its button ([TreeView.Glyph]: 9x9, closed then open). The middle is
    // 9px into the level, 8px in a tree with icons.
    static void treeBranch(const QStyleOption *option, QPainter *painter, const QTreeView *tree)
    {
        const QRect r = option->rect;
        const bool mirrored = option->direction == Qt::RightToLeft;
        const QModelIndex top = tree->model()->index(0, qMax(tree->treePosition(), 0),
                                                     tree->rootIndex());
        const int half = TreeItemX + (top.data(Qt::DecorationRole).isValid() ? 8 : 9);
        const int x = mirrored ? r.right() - half : r.x() + half;
        const int y = r.y() + r.height() / 2;
        const int out = mirrored ? -1 : 1;
        const bool sibling = option->state & State_Sibling;
        const QBrush line = option->palette.brush(QPalette::Dark);
        auto dot = [&](int dx, int dy) { painter->fillRect(dx, dy, 1, 1, line); };
        bool first = false;
        if (option->state & State_Item)
            first = tree->visualRect(top).y() == r.y();
        for (int dy = r.y(); dy <= r.bottom(); dy += 2) {
            if (dy < y ? !first && (sibling || option->state & State_Item) : dy > y && sibling)
                dot(x, dy);
        }
        if (!(option->state & State_Item)) {
            if (sibling && (y - r.y()) % 2 == 0)
                dot(x, y);
            return;
        }
        if (first && !sibling) {
            // A lone root has no lines but a dot before its button.
            dot(x - 5 * out, y);
        } else {
            for (int dx = 0; dx < TreeIndent + TreeItemX - half; dx += 2)
                dot(x + dx * out, y);
        }
        if (option->state & State_Children) {
            const QRect button(x - 4, y - 4, 9, 9);
            const int open = option->state & State_Open ? 1 : 0;
            const QImage glyph = luna::frame(QStringLiteral("tree-button"), open, 2);
            if (!glyph.isNull()) {
                painter->drawImage(button.topLeft(), glyph);
                return;
            }
            painter->fillRect(button, line);
            painter->fillRect(button.adjusted(1, 1, -1, -1), option->palette.base());
            painter->fillRect(x - 2, y, 5, 1, option->palette.text());
            if (!open)
                painter->fillRect(x, y - 2, 1, 5, option->palette.text());
        }
    }

    // Open or under the pointer, an item is COLOR_MENUHILIGHT with white text.
    void menuBarItem(const QStyleOptionMenuItem *item, QPainter *painter,
                     const QWidget *widget) const
    {
        const bool enabled = item->state & State_Enabled;
        const bool active = enabled && item->state & (State_Selected | State_Sunken);
        painter->fillRect(item->rect, active ? item->palette.highlight() : item->palette.window());
        int flags = Qt::AlignLeft | Qt::AlignTop | Qt::TextShowMnemonic | Qt::TextDontClip |
                    Qt::TextSingleLine;
        if (!proxy()->styleHint(SH_UnderlineShortcut, item, widget))
            flags |= Qt::TextHideMnemonic;
        painter->save();
        painter->setPen(!enabled ? item->palette.color(QPalette::Disabled, QPalette::Text)
                        : active ? item->palette.color(QPalette::HighlightedText)
                                 : item->palette.color(QPalette::ButtonText));
        painter->drawText(item->rect.adjusted(MenuBarItemHMargin, MenuBarItemTextY, 0, 0), flags,
                          item->text);
        painter->restore();
    }
};

}  // namespace

class WinXPStylePlugin : public QStylePlugin
{
    Q_OBJECT
    Q_PLUGIN_METADATA(IID QStyleFactoryInterface_iid FILE "style.json")

public:
    QStyle *create(const QString &key) override
    {
        return key.compare(QLatin1String("winxp"), Qt::CaseInsensitive) == 0 ? new WinXPStyle
                                                                               : nullptr;
    }
};

#include "style.moc"
