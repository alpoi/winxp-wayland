#!/usr/bin/env python3
"""Qt windows laid out as XP's, to compare the Qt theme with XP (tools/scenes/qt-*).

  qt-test find       Notepad's Find dialog, opened with Ctrl+F on "Hello"
  qt-test notepad    Notepad's window: its menu bar over an empty text edit
  qt-test controls [combo|tabs|tabs-side|spin|sliders|list|tree|toolbar]
                     scroll bars and progress bars, or combo boxes, tab widgets (their
                     tabs on top, or on the other sides), spin boxes, sliders, list views, tree views or tool bars, as xp.sh probe controls [...] opens
  qt-test settings   print the fonts, palette and style the session gives Qt programs
  qt-test text FACE HEIGHT WEIGHT ITALIC TEXT
                     Qt's measure of TEXT in a font, as xp.sh probe text prints GDI's: its
                     metrics, advances, ink and mnemonic underline
  qt-test text -     the same for each line of standard input, quoted as in a shell

Run it in the test VM's session with dev/vm/ctl run qt-test ...; nix/vm.nix wraps it with
PySide6. Each control is put where dev/vm/xp.sh probe finds XP's, at XP's size, as gtk-test.py
does, so a difference is the theme's.
"""

import itertools
import shlex
import sys

from PySide6.QtCore import QPointF, QRect, QSize, Qt
from PySide6.QtGui import (
    QAction,
    QColor,
    QFont,
    QFontMetrics,
    QGuiApplication,
    QIcon,
    QImage,
    QKeySequence,
    QPainter,
    QPalette,
    QPixmap,
    QTextLayout,
)
from PySide6.QtWidgets import (
    QAbstractItemView,
    QApplication,
    QCheckBox,
    QComboBox,
    QDialog,
    QGroupBox,
    QLabel,
    QLineEdit,
    QListWidget,
    QMainWindow,
    QMenu,
    QPlainTextEdit,
    QProgressBar,
    QPushButton,
    QRadioButton,
    QScrollBar,
    QSlider,
    QSpinBox,
    QTabWidget,
    QToolButton,
    QTreeWidget,
    QTreeWidgetItem,
    QWidget,
)

args = sys.argv[1:]
if args not in (
    ["find"],
    ["notepad"],
    ["controls"],
    ["controls", "combo"],
    ["controls", "tabs"],
    ["controls", "tabs-side"],
    ["controls", "spin"],
    ["controls", "sliders"],
    ["controls", "list"],
    ["controls", "tree"],
    ["controls", "toolbar"],
    ["settings"],
    ["text", "-"],
) and not (args[:1] == ["text"] and len(args) == 6):
    sys.exit(__doc__.strip())


def place(parent, controls):
    """Put each (widget, x, y, width, height) at its client-area rect from XP's probe."""
    for widget, x, y, w, h in controls:
        widget.setParent(parent)
        widget.setGeometry(x, y, w, h)


def find():
    # XP: #32770 "Find" 71,198 360x133, client 74,227 354x101. Find Next, the default button,
    # is disabled while the text is empty.
    win = QDialog()
    win.setWindowTitle("Find")
    win.setFixedSize(354, 101)
    # comdlg32's dialogs use "MS Shell Dlg", Microsoft Sans Serif, not the message font's Tahoma.
    font = QFont("Microsoft Sans Serif")
    font.setPointSizeF(8.25)
    font.setKerning(False)
    win.setFont(font)
    entry = QLineEdit()
    what = QLabel("Fi&nd what:")
    what.setBuddy(entry)
    # A static control's text is at its top.
    what.setAlignment(Qt.AlignmentFlag.AlignLeft | Qt.AlignmentFlag.AlignTop)
    up = QRadioButton("&Up")
    down = QRadioButton("&Down")
    down.setChecked(True)
    find_next = QPushButton("&Find Next")
    find_next.setEnabled(False)
    find_next.setDefault(True)
    entry.textChanged.connect(lambda text: find_next.setEnabled(bool(text)))
    cancel = QPushButton("Cancel")
    cancel.setAutoDefault(False)
    cancel.clicked.connect(win.close)
    place(
        win,
        [
            (what, 6, 13, 63, 13),
            (entry, 71, 11, 192, 20),
            (QCheckBox("Match &case"), 6, 68, 96, 20),
            (QGroupBox("Direction"), 161, 42, 102, 46),
            (up, 167, 62, 38, 20),
            (down, 207, 62, 53, 20),
            (find_next, 273, 8, 75, 23),
            (cancel, 273, 37, 75, 23),
        ],
    )
    # The group box is drawn under the radios, as XP's sibling is.
    win.findChild(QGroupBox).lower()
    entry.setFocus()
    return win


def notepad():
    # XP: Notepad 22,29 600x404: its menu bar at 26,59 592x20, then the edit control filling
    # its client area, 26,79 592x350, bordered, with both scroll bars always there.
    win = QMainWindow()
    win.setWindowTitle("Untitled - Notepad")
    win.setFixedSize(592, 370)
    menus = [
        (
            "&File",
            [
                "&New\tN",
                "&Open...\tO",
                "&Save\tS",
                "Save &As...",
                None,
                "Page Set&up...",
                "&Print...\tP",
                None,
                "E&xit",
            ],
        ),
        ("&Edit", ["&Undo", None, "Cu&t", "&Copy", "&Paste", "De&lete"]),
        ("F&ormat", ["&Word Wrap", "&Font..."]),
        ("&View", ["&Status Bar"]),
        ("&Help", ["&Help Topics", None, "&About Notepad"]),
    ]
    for title, items in menus:
        menu = win.menuBar().addMenu(title)
        for item in items:
            if item is None:
                menu.addSeparator()
                continue
            # "Label\tkey": Ctrl+key, as XP's menus show it.
            name, _, key = item.partition("\t")
            action = QAction(name, win)
            if key:
                action.setShortcut(QKeySequence(f"Ctrl+{key}"))
            menu.addAction(action)
    text = QPlainTextEdit()
    text.setVerticalScrollBarPolicy(Qt.ScrollBarPolicy.ScrollBarAlwaysOn)
    text.setHorizontalScrollBarPolicy(Qt.ScrollBarPolicy.ScrollBarAlwaysOn)
    win.setCentralWidget(text)
    return win


def controls():
    # As dev/vm/xp-probe/probe.c's controls window: client 330x175. A Win32 scroll bar's range
    # 0..max with a page is Qt's 0..max - page + 1, and one with nothing to scroll is disabled.
    win = QWidget()
    win.setWindowTitle("Controls")
    win.setFixedSize(330, 175)
    items = []
    for orientation, x, y, w, h in [
        (Qt.Orientation.Vertical, 10, 10, 17, 150),
        (Qt.Orientation.Vertical, 37, 10, 17, 150),
        (Qt.Orientation.Vertical, 64, 10, 17, 150),
        (Qt.Orientation.Horizontal, 91, 10, 200, 17),
        (Qt.Orientation.Horizontal, 91, 37, 200, 17),
        (Qt.Orientation.Horizontal, 91, 64, 200, 17),
    ]:
        top, page, value = [(99, 20, 30), (0, 1, 0), (999, 10, 500)][len(items) % 3]
        bar = QScrollBar(orientation)
        bar.setRange(0, max(top - page + 1, 0))
        bar.setPageStep(page)
        bar.setValue(value)
        bar.setEnabled(top >= page)
        items.append((bar, x, y, w, h))
    for y, value in [(91, 0), (119, 37), (147, 100)]:
        items.append((progress(value), 91, y, 200, 18))
    items.append((progress(37, Qt.Orientation.Vertical), 301, 10, 18, 150))
    place(win, items)
    return win


def combo_controls():
    # As probe.c's combo set: combo boxes with an edit and without, enabled and disabled, the
    # last focused. Each is 150x21, as XP makes it for Tahoma 8pt.
    win = QWidget()
    win.setWindowTitle("Controls")
    win.setFixedSize(330, 175)
    items = []
    for editable, x, y, disabled, current in [
        (True, 10, 10, False, 0),
        (False, 10, 41, False, 1),
        (True, 170, 10, True, 0),
        (False, 170, 41, True, 1),
        (False, 10, 72, False, 2),
    ]:
        box = QComboBox()
        box.setEditable(editable)
        box.addItems(["Hello", "World", "Notepad", "Calculator"])
        box.setCurrentIndex(current)
        box.setEnabled(not disabled)
        items.append((box, x, y, 150, 21))
    place(win, items)
    items[-1][0].setFocus()
    return win


def tab_controls():
    # As probe.c's tabs set: tab widgets with the middle, first and last tab selected, the last
    # disabled, each page empty.
    win = QWidget()
    win.setWindowTitle("Controls")
    win.setFixedSize(330, 175)
    items = []
    for x, y, w, h, count, current, disabled in [
        (10, 10, 310, 75, 3, 1, False),
        (10, 92, 150, 73, 2, 0, False),
        (170, 92, 150, 73, 2, 1, True),
    ]:
        tabs = QTabWidget()
        for name in ["General", "Advanced", "Options"][:count]:
            tabs.addTab(QWidget(), name)
        tabs.setCurrentIndex(current)
        tabs.setEnabled(not disabled)
        items.append((tabs, x, y, w, h))
    place(win, items)
    # The window keeps the focus, as XP's: no tab control has it.
    win.setFocus()
    return win


def side_tab_controls():
    # As probe.c's tabs-side set: tabs at the bottom, the middle and the first selected, and on the
    # left and the right.
    win = QWidget()
    win.setWindowTitle("Controls")
    win.setFixedSize(330, 175)
    items = []
    for side, x, y, w, h, count, current in [
        (QTabWidget.TabPosition.South, 10, 10, 170, 73, 3, 1),
        (QTabWidget.TabPosition.South, 10, 92, 170, 73, 2, 0),
        (QTabWidget.TabPosition.West, 190, 5, 60, 165, 3, 1),
        (QTabWidget.TabPosition.East, 260, 5, 60, 165, 3, 1),
    ]:
        tabs = QTabWidget()
        tabs.setTabPosition(side)
        for name in ["General", "Advanced", "Options"][:count]:
            tabs.addTab(QWidget(), name)
        tabs.setCurrentIndex(current)
        items.append((tabs, x, y, w, h))
    place(win, items)
    win.setFocus()
    win.show()
    # Each tab's item rect, less the room it has to grow into, as xp.sh probe items prints it.
    for tabs, x, y, _, _ in items:
        bar, page = tabs.tabBar(), tabs.currentWidget()
        origin = page.mapTo(win, page.rect().topLeft())
        print("display", origin.toTuple(), page.size().toTuple(), flush=True)
        for i in range(bar.count()):
            r = bar.tabRect(i).translated(bar.mapTo(win, bar.rect().topLeft()))
            print(i, r.getRect(), flush=True)
    return win


def spin_controls():
    # As probe.c's spin set: 0..10, between its limits, at the upper one, disabled, and taller.
    win = QWidget()
    win.setWindowTitle("Controls")
    win.setFixedSize(330, 175)
    items = []
    for x, y, w, h, value, disabled in [
        (10, 10, 60, 20, 5, False),
        (90, 10, 60, 20, 10, False),
        (170, 10, 60, 20, 5, True),
        (10, 50, 60, 23, 5, False),
        (90, 50, 100, 31, 0, False),
    ]:
        box = QSpinBox()
        box.setRange(0, 10)
        box.setValue(value)
        box.setEnabled(not disabled)
        items.append((box, x, y, w, h))
    place(win, items)
    win.setFocus()
    return win


def slider_controls():
    # As probe.c's sliders set: 0..10. A vertical trackbar's least value is at its top.
    win = QWidget()
    win.setWindowTitle("Controls")
    win.setFixedSize(330, 175)
    across, down = Qt.Orientation.Horizontal, Qt.Orientation.Vertical
    below, above = QSlider.TickPosition.TicksBelow, QSlider.TickPosition.TicksAbove
    both, none = QSlider.TickPosition.TicksBothSides, QSlider.TickPosition.NoTicks
    items = []
    for orientation, ticks, x, y, w, h, interval, value, disabled in [
        (across, below, 10, 10, 150, 30, 1, 3, False),
        (across, above, 170, 10, 150, 30, 1, 7, False),
        (across, both, 10, 50, 150, 40, 2, 0, False),
        (across, none, 170, 50, 150, 30, 1, 10, False),
        (across, below, 10, 100, 150, 30, 1, 3, True),
        (across, none, 10, 140, 150, 30, 1, 3, True),
        (down, below, 180, 90, 30, 80, 1, 3, False),
        (down, above, 230, 90, 30, 80, 1, 7, False),
        (down, none, 280, 90, 30, 80, 1, 5, False),
    ]:
        slider = QSlider(orientation)
        slider.setRange(0, 10)
        slider.setTickPosition(ticks)
        slider.setTickInterval(interval)
        slider.setInvertedAppearance(orientation == down)
        slider.setValue(value)
        slider.setEnabled(not disabled)
        items.append((slider, x, y, w, h))
    place(win, items)
    win.setFocus()
    return win


def square_icon():
    """probe.c's icon: a 14x14 square in 16x16."""
    pixmap = QPixmap(16, 16)
    pixmap.fill(Qt.GlobalColor.transparent)
    painter = QPainter(pixmap)
    painter.fillRect(1, 1, 14, 14, QColor(0, 128, 128))
    painter.end()
    return QIcon(pixmap)


def list_controls():
    # As probe.c's list set: list views with a header, the first with single cells selected,
    # as a list view's labels, the third with rows and icons, focused; and a list box.
    win = QWidget()
    win.setWindowTitle("Controls")
    win.setFixedSize(330, 175)
    names = ["Hello", "World", "Notepad", "Calculator"]
    sizes = ["1 KB", "24 KB", "66 KB", "112 KB"]
    right = Qt.AlignmentFlag.AlignRight | Qt.AlignmentFlag.AlignVCenter
    items = []
    for x, y, w, h, icons, disabled in [
        (10, 10, 190, 75, False, False),
        (210, 10, 110, 75, False, True),
        (10, 95, 190, 70, True, False),
    ]:
        view = QTreeWidget()
        view.setRootIsDecorated(False)
        view.setColumnCount(1 if disabled else 2)
        view.setHeaderLabels(["Name", "Size"][: view.columnCount()])
        view.header().setStretchLastSection(False)
        view.header().setSectionsClickable(True)
        view.header().resizeSection(0, 80)
        if not disabled:
            view.header().resizeSection(1, 60)
            view.headerItem().setTextAlignment(1, right)
        view.header().setSortIndicatorShown(True)
        order = Qt.SortOrder.DescendingOrder if icons else Qt.SortOrder.AscendingOrder
        view.header().setSortIndicator(1 if icons else 0, order)
        for name, size in list(zip(names, sizes))[: 4 if icons else 3]:
            item = QTreeWidgetItem([name, size])
            item.setTextAlignment(1, right)
            if icons:
                item.setIcon(0, square_icon())
            view.addTopLevelItem(item)
        if not icons:
            view.setSelectionBehavior(QAbstractItemView.SelectionBehavior.SelectItems)
        view.setCurrentItem(view.topLevelItem(1), 0)
        view.setEnabled(not disabled)
        items.append((view, x, y, w, h))
    box = QListWidget()
    box.addItems(names)
    box.setCurrentRow(1)
    items.append((box, 210, 95, 110, 70))
    place(win, items)
    items[2][0].setFocus()
    return win


def tree_controls():
    # As probe.c's tree set: the second with icons, focused; the disabled one with a lone item.
    win = QWidget()
    win.setWindowTitle("Controls")
    win.setFixedSize(330, 175)
    nodes = [
        ("Desktop", 0, True),
        ("My Documents", 1, False),
        ("My Music", 2, False),
        ("My Computer", 1, True),
        ("Local Disk", 2, False),
        ("Control Panel", 2, False),
        ("Recycle Bin", 1, False),
        ("Network", 0, False),
    ]
    items = []
    for x, y, w, h, icons, disabled in [
        (10, 10, 140, 118, False, False),
        (160, 10, 160, 118, True, False),
        (10, 138, 140, 27, False, True),
    ]:
        view = QTreeWidget()
        view.setHeaderHidden(True)
        parents = [view.invisibleRootItem()]
        made = []
        for name, depth, _ in nodes[: 2 if disabled else None]:
            item = QTreeWidgetItem([name])
            if icons:
                item.setIcon(0, square_icon())
            parents[depth].addChild(item)
            parents[depth + 1 :] = [item]
            made.append(item)
        if not disabled:
            for item, (_, _, expanded) in zip(made, nodes):
                item.setExpanded(expanded)
        view.setCurrentItem(made[0 if disabled else 1])
        view.setEnabled(not disabled)
        items.append((view, x, y, w, h))
    place(win, items)
    items[1][0].setFocus()
    return win


def striped_icon():
    """probe.c's: the same square in seven stripes, the last half transparent."""
    image = QImage(16, 16, QImage.Format.Format_ARGB32)
    image.fill(0)
    for i, color in enumerate(
        [0xFF000000, 0xFFFFFFFF, 0xFFFF0000, 0xFF00FF00, 0xFF0000FF, 0xFF008080, 0x80000000]
    ):
        for x in range(2):
            for y in range(1, 15):
                image.setPixel(1 + 2 * i + x, y, color)
    return QIcon(QPixmap.fromImage(image))


def toolbar_controls():
    # As probe.c's toolbar set: a main window's tool bars, icons alone and one too long on a line,
    # then text beside the icons; and tool buttons on the window, with text under and alone.
    # All 1px lower than XP's: a QToolBar has a margin above its buttons too.
    win = QMainWindow()
    win.setWindowTitle("Controls")
    win.setFixedSize(330, 176)
    win.setIconSize(QSize(16, 16))
    icon = striped_icon()
    beside = Qt.ToolButtonStyle.ToolButtonTextBesideIcon
    under = Qt.ToolButtonStyle.ToolButtonTextUnderIcon
    alone, text = Qt.ToolButtonStyle.ToolButtonIconOnly, Qt.ToolButtonStyle.ToolButtonTextOnly
    split = QToolButton.ToolButtonPopupMode.MenuButtonPopup
    whole = QToolButton.ToolButtonPopupMode.InstantPopup
    menu = QMenu(win)
    menu.addActions([QAction("Hello", win), QAction("World", win)])

    def button(name, style, enabled=True, checked=None, popup=None):
        button = QToolButton()
        button.setAutoRaise(True)
        button.setIconSize(QSize(16, 16))
        button.setText(name)
        # A tool bar shows a tooltip for a button without its text only.
        if style == alone:
            button.setToolTip(name)
        button.setToolButtonStyle(style)
        button.setEnabled(enabled)
        if style != text:
            button.setIcon(icon)
        if checked is not None:
            button.setCheckable(True)
            button.setChecked(checked)
        if popup:
            button.setMenu(menu)
            button.setPopupMode(popup)
        return button

    def bar(buttons):
        bar = win.addToolBar("Bar")
        for b in buttons:
            if b:
                bar.addWidget(b)
            else:
                bar.addSeparator()
        return bar

    first = bar(
        [
            button("New", alone),
            button("Open", alone, enabled=False),
            None,
            button("Bold", alone, checked=True),
            button("Italic", alone, enabled=False, checked=True),
            None,
            button("Back", alone, popup=split),
            button("Views", alone, popup=whole),
        ]
    )
    print("first bar", first.sizeHint().toTuple(), flush=True)
    # XP leaves 6px after the last button.
    first.setFixedWidth(204)
    bar([button("Views", beside, popup=whole), button("Search", beside), button("Folders", beside)])
    win.addToolBarBreak()
    bar(
        [
            button("Search", beside),
            button("Folders", beside, checked=True),
            None,
            button("Copy", beside, enabled=False),
            button("Back", beside, popup=split),
        ]
    )
    for y, h, buttons in [
        (
            76,
            44,
            [
                button("Search", under),
                button("Folders", under, checked=True),
                button("Copy", under, enabled=False),
                button("Back", under, popup=split),
                button("Views", under, popup=whole),
            ],
        ),
        (
            136,
            22,
            [
                button("Search", text),
                button("Copy", text, enabled=False),
                button("Folders", text, checked=True),
                button("Views", text, popup=whole),
            ],
        ),
    ]:
        x = 10
        for b in buttons:
            hint = b.sizeHint()
            print(b.text(), hint.toTuple(), flush=True)
            place(win, [(b, x, y, hint.width(), h)])
            x += hint.width()
    win.setFocus()
    return win


def progress(value, orientation=Qt.Orientation.Horizontal):
    bar = QProgressBar()
    bar.setOrientation(orientation)
    bar.setRange(0, 100)
    bar.setValue(value)
    bar.setTextVisible(False)
    return bar


def settings():
    print("platform", QGuiApplication.platformName(), "style", app.style().name())
    print("font", app.font().toString())
    metrics = QFontMetrics(app.font())
    print(
        "font metrics: ascent",
        metrics.ascent(),
        "descent",
        metrics.descent(),
        "height",
        metrics.height(),
    )
    box = QComboBox()
    box.addItems(["Hello", "World"])
    print("combo box size hint", box.sizeHint().toTuple(), "editable", end=" ")
    box.setEditable(True)
    print(box.sizeHint().toTuple())
    print("spin box size hint", QSpinBox().sizeHint().toTuple())
    slider = QSlider(Qt.Orientation.Horizontal)
    slider.setTickPosition(QSlider.TickPosition.TicksBelow)
    print("slider size hint", slider.sizeHint().toTuple())
    palette = app.palette()
    for role in ("Window", "Base", "Text", "Button", "Highlight", "ToolTipBase"):
        print(role, palette.color(getattr(QPalette.ColorRole, role)).name())


def text(face, height, weight, italic, shown):
    pad = 16  # xpprobe's
    font = QFont(face)
    font.setPixelSize(abs(int(height)))
    font.setWeight(QFont.Weight(int(weight)))
    font.setItalic(italic != "0")
    font.setKerning(False)
    metrics = QFontMetrics(font)
    print(f'font "{face}" height={height} weight={weight} italic={italic}')
    print(
        f"metrics height={metrics.height()} ascent={metrics.ascent()}"
        f" descent={metrics.descent()} leading={metrics.leading()}"
    )
    plain = shown.replace("&", "")
    layout = QTextLayout(plain, font)
    layout.beginLayout()
    line = layout.createLine()
    line.setPosition(QPointF(0, 0))
    layout.endLayout()
    ends = [line.cursorToX(i)[0] for i in range(len(plain) + 1)]
    print(f"extent {ends[-1]:g}x{metrics.height()}")
    print("advances", *(f"{b - a:g}" for a, b in itertools.pairwise(ends)))

    def draw(flag):
        size = QSize(round(ends[-1]) + 2 * pad + metrics.height(), metrics.height() + 2 * pad)
        image = QImage(size, QImage.Format.Format_RGB32)
        image.fill(Qt.GlobalColor.white)
        painter = QPainter(image)
        painter.setFont(font)
        painter.drawText(QRect(pad, pad, size.width(), size.height()), flag, shown)
        painter.end()
        return image

    def box(name, image, base):
        spots = [
            (x, y)
            for y in range(image.height())
            for x in range(image.width())
            if image.pixel(x, y) != (base.pixel(x, y) if base else 0xFFFFFFFF)
        ]
        if spots:
            xs, ys = zip(*spots)
            w, h = max(xs) - min(xs) + 1, max(ys) - min(ys) + 1
            print(f"{name} {min(xs) - pad},{min(ys) - pad} {w}x{h}")

    hidden = draw(Qt.TextFlag.TextHideMnemonic)
    box("ink", hidden, None)
    box("underline", draw(Qt.TextFlag.TextShowMnemonic), hidden)


app = QApplication([sys.argv[0]])
if args[0] == "settings":
    settings()
    sys.exit()
if args[0] == "text":
    for words in [args[1:]] if args[1:] != ["-"] else map(shlex.split, sys.stdin):
        text(*words)
    sys.exit()
if args[1:]:
    win = {
        "combo": combo_controls,
        "tabs": tab_controls,
        "tabs-side": side_tab_controls,
        "spin": spin_controls,
        "sliders": slider_controls,
        "list": list_controls,
        "tree": tree_controls,
        "toolbar": toolbar_controls,
    }[args[1]]()
else:
    win = {"find": find, "notepad": notepad, "controls": controls}[args[0]]()
win.show()
app.exec()
