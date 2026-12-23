// The "winxp" style: Qt's Windows style, whose metrics are classic Windows', with Luna's controls
// drawn from luna.msstyles' bitmaps (luna.h) as XP's uxtheme draws them. Each part names its
// luna.msstyles section; its numbers are measured against XP (tools/scenes/qt-*). Without the
// assets a part falls back to the Windows style's.
#include "luna.h"

#include <QAbstractButton>
#include <QComboBox>
#include <QGroupBox>
#include <QPainter>
#include <QProxyStyle>
#include <QScrollBar>
#include <QStyleFactory>
#include <QStyleOption>
#include <QStylePlugin>
#include <QTabBar>

#include <utility>

namespace {

// Luna's text colour for a disabled button, check box or radio ([Button.*] TextColor).
const QColor buttonDisabledText(0xa1, 0xa1, 0x92);
// [Button.GroupBox] TextColor.
const QRgb groupBoxText = 0xff0046d5;
// [Edit] BorderColor: a bordered edit's 1px outline, inside which XP fills the background.
const QColor editBorder(0x7f, 0x9d, 0xb9);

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

    void polish(QWidget *widget) override
    {
        QProxyStyle::polish(widget);
        // Hot states need hover events.
        if (qobject_cast<QAbstractButton *>(widget) || qobject_cast<QComboBox *>(widget) ||
            qobject_cast<QScrollBar *>(widget) || qobject_cast<QTabBar *>(widget))
            widget->setAttribute(Qt::WA_Hover);
    }

    void unpolish(QWidget *widget) override
    {
        if (qobject_cast<QAbstractButton *>(widget) || qobject_cast<QComboBox *>(widget) ||
            qobject_cast<QScrollBar *>(widget) || qobject_cast<QTabBar *>(widget))
            widget->setAttribute(Qt::WA_Hover, false);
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
            }
            break;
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
        return QProxyStyle::subControlRect(control, option, sub, widget);
    }

    int pixelMetric(PixelMetric metric, const QStyleOption *option,
                    const QWidget *widget) const override
    {
        switch (metric) {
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
        default:
            return QProxyStyle::pixelMetric(metric, option, widget);
        }
    }

    int styleHint(StyleHint hint, const QStyleOption *option, const QWidget *widget,
                  QStyleHintReturn *data) const override
    {
        switch (hint) {
        case SH_GroupBox_TextLabelColor:
            return int(groupBoxText);
        case SH_EtchDisabledText:
        case SH_DitherDisabledText:
            // Themed controls draw disabled text flat, in their own grey.
            return 0;
        default:
            return QProxyStyle::styleHint(hint, option, widget, data);
        }
    }

private:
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
    // rounded down, inside its ContentMargins of 4 at each end, where there is room.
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
        if (content.width() >= gripper.width() && content.height() >= gripper.height())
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
    // the end. A
    // vertical bar fills from the bottom. A busy bar (no range) is the Windows style's.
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
