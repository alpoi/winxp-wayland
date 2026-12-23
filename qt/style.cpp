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
