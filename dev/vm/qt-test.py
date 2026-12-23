#!/usr/bin/env python3
"""Qt windows laid out as XP's, to compare the Qt theme with XP (tools/scenes/qt-*).

  qt-test find       Notepad's Find dialog, opened with Ctrl+F on "Hello"
  qt-test settings   print the fonts, palette and style the session gives Qt programs

Run it in the test VM's session with dev/vm/ctl run qt-test ...; nix/vm.nix wraps it with
PySide6. Each control is put where dev/vm/xp.sh probe finds XP's, at XP's size, as gtk-test.py
does, so a difference is the theme's.
"""

import sys

from PySide6.QtCore import Qt
from PySide6.QtGui import QFont, QGuiApplication, QPalette
from PySide6.QtWidgets import (
    QApplication,
    QCheckBox,
    QDialog,
    QGroupBox,
    QLabel,
    QLineEdit,
    QPushButton,
    QRadioButton,
)

args = sys.argv[1:]
if len(args) != 1 or args[0] not in ("find", "settings"):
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


def settings():
    print("platform", QGuiApplication.platformName(), "style", app.style().name())
    print("font", app.font().toString())
    palette = app.palette()
    for role in ("Window", "Base", "Text", "Button", "Highlight", "ToolTipBase"):
        print(role, palette.color(getattr(QPalette.ColorRole, role)).name())


app = QApplication([sys.argv[0]])
if args[0] == "settings":
    settings()
    sys.exit()
win = find()
win.show()
app.exec()
