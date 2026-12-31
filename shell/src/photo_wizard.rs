//! XP's Photo Printing Wizard (photowiz.dll), from Print in a picture's menu: a welcome, which
//! pictures to print if there are several, the printer, the layout with its preview, the printing,
//! and how it went. Each control is at its place and size in the 558x434 client area (`xp.sh
//! probe windows`, scenes `photo*`).
//!
//! The pages are drawn to a PDF file of the printer's paper, which `lp` prints (print.rs).

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use gdk4_wayland::prelude::*;
use gtk::gdk_pixbuf::{Colorspace, Pixbuf};
use gtk::prelude::*;
use gtk::{cairo, gdk, gio, glib};

use crate::browse::set_color;
use crate::photo_layouts::{self, Layout, Paper, Picture};
use crate::photo_lists::{Layouts, Pictures};
use crate::print::{self, Printer};
use crate::wizard::{bar, button, fill, header, label, page, panel, picture};
use crate::{dialogs, luna, message_box};

const TITLE: &str = "Photo Printing Wizard";
const ERROR: &str = "Photo Printing Wizard Error";
const SIZE: (i32, i32) = (558, 387);
/// The progress bar's length.
const BAR: i32 = 452;
/// The most often a picture can be used.
const MOST_USES: usize = 15;
/// The preview's height, and the most of its width.
const PREVIEW: (i32, i32) = (236, 228);
/// The longest side, in pixels, of a picture on the screen, and how many of one there are to an
/// inch on paper at most.
const ON_SCREEN: i32 = 480;
const DPI: f64 = 300.0;

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Welcome,
    Pictures,
    Printer,
    Layout,
    Printing,
    Done,
}

struct Wizard {
    window: gtk::ApplicationWindow,
    page: Cell<Page>,
    pages: [(Page, gtk::Fixed); 6],
    files: Vec<PathBuf>,
    pictures: Rc<Pictures>,
    select_all: gtk::Button,
    clear_all: gtk::Button,
    /// That some of the pictures can't be printed.
    left_out: gtk::Label,
    printers: RefCell<Vec<Printer>>,
    printer: gtk::DropDown,
    preferences: gtk::Button,
    /// "Currently selected paper:" and which.
    paper: [gtk::Label; 2],
    no_printer: gtk::Label,
    layouts: Rc<Layouts>,
    preview: gtk::DrawingArea,
    uses: gtk::Entry,
    blocks: Vec<gtk::Box>,
    doing: gtk::Label,
    cancel_printing: gtk::Button,
    outcome: gtk::Label,
    back: gtk::Button,
    next: gtk::Button,
    cancel: gtk::Button,
    /// What's being printed.
    job: RefCell<Option<Arc<Progress>>>,
    /// Whether it's asking to cancel that.
    asking: Cell<bool>,
    /// Whether all the pictures were loaded, so that `pictures` has those that can be printed.
    loaded: Cell<bool>,
}

/// How far a job is, and what the wizard wants of it.
#[derive(Default)]
struct Progress {
    page: AtomicUsize,
    drawn: AtomicUsize,
    held: AtomicBool,
    stopped: AtomicBool,
}

/// What to print, in the thread that draws it.
struct Job {
    files: Vec<(PathBuf, String)>,
    pages: Vec<Vec<usize>>,
    layout: &'static Layout,
    paper: Paper,
    to: PathBuf,
}

/// Open the wizard for `files`. The `desktop` gets the keyboard once it closes.
pub fn open(desktop: &gtk::Window, files: &[gio::File]) {
    let window = gtk::ApplicationWindow::builder()
        .title(TITLE)
        .icon_name("winxp-photo-wizard")
        .resizable(false)
        .build();
    window.set_application(desktop.application().as_ref());
    window.add_css_class("wizard");
    window.add_css_class("photo-wizard");
    dialogs::keep_access_keys(&window, message_box::by_keyboard());
    dialogs::keep_focus(&window, message_box::by_keyboard());
    message_box::follow_input(&window);

    let wizard = Wizard::new(&window, files.iter().filter_map(gio::File::path).collect());
    wizard.connect();
    window.connect_close_request({
        // The window holds the wizard, until it closes.
        let wizard = RefCell::new(Some(wizard.clone()));
        move |_| {
            let printing = wizard
                .borrow()
                .as_ref()
                .filter(|w| w.page.get() == Page::Printing)
                .cloned();
            if let Some(wizard) = printing {
                wizard.ask_to_cancel();
                return glib::Propagation::Stop;
            }
            wizard.take();
            glib::Propagation::Proceed
        }
    });
    dialogs::close_on_escape(&window);
    window.connect_unmap({
        let desktop = desktop.downgrade();
        move |_| {
            if let Some(desktop) = desktop.upgrade() {
                message_box::give_keyboard(&desktop);
            }
        }
    });
    wizard.show_page(Page::Welcome);
    window.present();
    // labwc places it by its ID (compositor/labwc/rc.xml).
    if let Some(toplevel) = window
        .surface()
        .and_downcast::<gdk4_wayland::WaylandToplevel>()
    {
        toplevel.set_application_id("winxp-photo-wizard");
    }
    glib::spawn_future_local({
        let wizard = wizard.clone();
        async move { wizard.find_printers().await }
    });
    glib::spawn_future_local(async move { wizard.load().await });
}

/// The first page and the last: the wizard's big picture, and a heading.
fn end_page(fixed: &gtk::Fixed, heading: &str) -> gtk::Fixed {
    let page = page(fixed, SIZE);
    let white = panel(&page, "white", (0, 0, SIZE.0, SIZE.1));
    white.append(&picture(luna::photo_wizard("side"), 164, SIZE.1));
    label(&page, heading, 173, 13).add_css_class("heading");
    page
}

fn middle_page(fixed: &gtk::Fixed, title: &str, subtitle: &str) -> gtk::Fixed {
    let page = page(fixed, SIZE);
    header(&page, SIZE.0, title, subtitle, luna::photo_wizard("header"));
    page
}

/// A button wider than a wizard's own, or lower too.
fn wide_button(
    page: &gtk::Fixed,
    text: &str,
    (x, y, width, height): (i32, i32, i32, i32),
) -> gtk::Button {
    let button = button(page, text, x, y);
    button.set_size_request(width, height);
    if height < 23 {
        button.add_css_class("low");
    }
    button
}

impl Wizard {
    fn new(window: &gtk::ApplicationWindow, files: Vec<PathBuf>) -> Rc<Self> {
        let fixed = gtk::Fixed::new();
        fixed.set_size_request(558, 434);

        let welcome = end_page(&fixed, "Welcome to the Photo Printing Wizard");
        // Broken where XP wraps it in its 330px.
        label(
            &welcome,
            "This wizard helps you format and print photographs from a digital\n\
             camera or scanner.\n\n\
             You can also use this wizard to print photographs or other types of\n\
             images directly from your computer.",
            173,
            75,
        );
        label(&welcome, "To continue, click Next.", 173, 358);

        let select = middle_page(
            &fixed,
            "Picture Selection",
            "Pictures with check marks will be printed.  To print all pictures, click Select All.",
        );
        let pictures = Pictures::new();
        select.put(&pictures.view((537, 271)), 11.0, 69.0);
        let left_out = label(
            &select,
            "Note: Items the wizard cannot print are not displayed.",
            11,
            355,
        );
        left_out.set_visible(false);
        let select_all = button(&select, "_Select All", 392, 352);
        let clear_all = button(&select, "_Clear All", 473, 352);

        let options = middle_page(
            &fixed,
            "Printing Options",
            "Select the printer and paper you want to use.",
        );
        let text = label(&options, "What printe_r do you want to use?", 44, 80);
        let printer = gtk::DropDown::from_strings(&[""]);
        printer.set_size_request(285, 21);
        text.set_use_underline(true);
        text.set_mnemonic_widget(Some(&printer));
        options.put(&printer, 44.0, 100.0);
        let install = wide_button(&options, "In_stall Printer...", (340, 100, 144, 21));
        label(
            &options,
            "Your prints will look best if you select the correct paper before printing. To \
             select paper, click\nPrinting Preferences.",
            44,
            154,
        );
        let preferences = wide_button(&options, "Printing _Preferences", (44, 197, 144, 21));
        let paper = [
            label(&options, "Currently selected paper:", 44, 230),
            label(&options, "", 179, 230),
        ];
        let no_printer = label(
            &options,
            "You cannot continue unless you install a printer.",
            44,
            284,
        );

        let layout = middle_page(
            &fixed,
            "Layout Selection",
            "Select a layout from the choices below.",
        );
        let layouts = Layouts::new(photo_layouts::all(is_metric()));
        let text = label(&layout, "_Available layouts:", 32, 80);
        text.set_use_underline(true);
        text.set_mnemonic_widget(Some(layouts.area()));
        layout.put(&layouts.view((242, 228)), 32.0, 108.0);
        label(&layout, "Print preview:", 299, 80);
        let preview = gtk::DrawingArea::new();
        layout.put(&preview, 299.0, 108.0);
        let text = label(&layout, "Nu_mber of times to use each picture:", 32, 352);
        let uses = gtk::Entry::builder()
            .text("1")
            .max_length(2)
            .activates_default(true)
            .input_purpose(gtk::InputPurpose::Digits)
            .build();
        uses.set_size_request(42, 20);
        text.set_use_underline(true);
        text.set_mnemonic_widget(Some(&uses));
        layout.put(&uses, 214.0, 350.0);
        let step = |class: &str, y: i32, by: isize| {
            let step = gtk::Button::builder()
                .css_classes(["spin", class])
                .focusable(false)
                .build();
            step.set_size_request(17, 10);
            layout.put(&step, 256.0, y.into());
            let uses = uses.clone();
            step.connect_clicked(move |_| step_uses(&uses, by));
        };
        step("up", 350, 1);
        step("down", 360, -1);

        let printing = middle_page(
            &fixed,
            "Please Wait",
            "The wizard is sending your pictures to the printer.",
        );
        let blocks = bar(&printing, (53, 194, BAR, 13));
        let doing = label(&printing, "", 53, 220);
        doing.set_size_request(BAR, -1);
        doing.set_xalign(0.5);
        let cancel_printing = wide_button(&printing, "_Cancel Printing", (203, 274, 152, 23));

        let done = end_page(&fixed, "Completing the Photo Printing\nWizard");
        let outcome = label(&done, "", 173, 65);
        outcome.set_size_request(293, -1);
        outcome.set_max_width_chars(0);
        outcome.set_wrap(true);
        label(&done, "To close this wizard, click Finish.", 173, 358);

        panel(&fixed, "etched", (0, 387, 558, 2));
        window.set_child(Some(&fixed));
        install.connect_clicked(|_| print::add_printer());
        Rc::new(Wizard {
            back: button(&fixed, "< _Back", 313, 401),
            next: button(&fixed, "_Next >", 388, 401),
            cancel: button(&fixed, "Cancel", 473, 401),
            window: window.clone(),
            page: Cell::new(Page::Welcome),
            pages: [
                (Page::Welcome, welcome),
                (Page::Pictures, select),
                (Page::Printer, options),
                (Page::Layout, layout),
                (Page::Printing, printing),
                (Page::Done, done),
            ],
            files,
            pictures,
            select_all,
            clear_all,
            left_out,
            printers: RefCell::default(),
            printer,
            preferences,
            paper,
            no_printer,
            layouts,
            preview,
            uses,
            blocks,
            doing,
            cancel_printing,
            outcome,
            job: RefCell::default(),
            asking: Cell::new(false),
            loaded: Cell::new(false),
        })
    }

    fn connect(self: &Rc<Self>) {
        // The window's handlers don't hold the wizard: the window does.
        let on = |run: fn(&Rc<Wizard>)| {
            let wizard = Rc::downgrade(self);
            move || {
                if let Some(wizard) = wizard.upgrade() {
                    run(&wizard);
                }
            }
        };
        let pressed = |button: &gtk::Button, run: fn(&Rc<Wizard>)| {
            let run = on(run);
            button.connect_clicked(move |_| run());
        };
        pressed(&self.back, Wizard::go_back);
        pressed(&self.next, Wizard::go_on);
        pressed(&self.cancel, |w| w.window.close());
        pressed(&self.cancel_printing, Wizard::ask_to_cancel);
        pressed(&self.select_all, |w| w.pictures.choose_all(true));
        pressed(&self.clear_all, |w| w.pictures.choose_all(false));
        pressed(&self.preferences, |w| {
            if let Some(printer) = w.chosen_printer() {
                print::set_up(&printer);
            }
        });
        self.pictures.connect_changed(on(|w| {
            w.update_buttons();
            w.preview.queue_draw();
        }));
        self.layouts.connect_changed(on(|w| w.preview.queue_draw()));
        let run = on(Wizard::show_printer);
        self.printer.connect_selected_notify(move |_| run());
        // A printer may have been added, or its paper changed, in CUPS' pages.
        let run = on(|w| {
            if w.window.is_active() && w.page.get() == Page::Printer {
                let w = w.clone();
                glib::spawn_future_local(async move { w.find_printers().await });
            }
        });
        self.window.connect_is_active_notify(move |_| run());
        let run = on(|w| w.preview.queue_draw());
        self.uses.connect_changed(move |uses| {
            let text = uses.text();
            let digits: String = text.chars().filter(char::is_ascii_digit).collect();
            let most = digits
                .parse::<usize>()
                .map_or(digits, |n| n.min(MOST_USES).to_string());
            if text != most {
                // Once GTK is done with this change.
                let uses = uses.clone();
                glib::idle_add_local_once(move || uses.set_text(&most));
            }
            run();
        });
        let keys = gtk::EventControllerKey::new();
        let uses = self.uses.downgrade();
        keys.connect_key_pressed(move |_, key, _, _| {
            let by = match key {
                gdk::Key::Up | gdk::Key::KP_Up => 1,
                gdk::Key::Down | gdk::Key::KP_Down => -1,
                _ => return glib::Propagation::Proceed,
            };
            if let Some(uses) = uses.upgrade() {
                step_uses(&uses, by);
            }
            glib::Propagation::Stop
        });
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        self.uses.add_controller(keys);
        let weak = Rc::downgrade(self);
        self.preview.set_draw_func(move |_, cr, width, height| {
            if let Some(wizard) = weak.upgrade()
                && let Err(e) = wizard.draw_preview(cr, width, height)
            {
                log!("cannot draw the preview: {e}");
            }
        });
    }

    fn show_page(&self, page: Page) {
        self.page.set(page);
        if page == Page::Printing {
            // As in XP, nothing has the focus, nor is the default. Taken before the focused button
            // is disabled, or GTK moves it to Cancel.
            gtk::prelude::GtkWindowExt::set_focus(&self.window, None::<&gtk::Widget>);
        }
        for (of, fixed) in &self.pages {
            fixed.set_visible(*of == page);
        }
        self.next.set_label(if page == Page::Done {
            "Finish"
        } else {
            "_Next >"
        });
        self.update_buttons();
        match page {
            Page::Welcome | Page::Done => self.next.grab_focus(),
            Page::Pictures => self.pictures.area().grab_focus(),
            Page::Printer => self.printer.grab_focus(),
            Page::Layout => self.layouts.area().grab_focus(),
            Page::Printing => {
                self.window.set_default_widget(None::<&gtk::Widget>);
                true
            }
        };
    }

    /// Back is the default while there's no going on.
    fn update_buttons(&self) {
        let page = self.page.get();
        let next = match page {
            Page::Welcome | Page::Layout | Page::Done => true,
            Page::Pictures => self.pictures.any_chosen(),
            Page::Printer => !self.printers.borrow().is_empty(),
            Page::Printing => false,
        };
        self.next.set_sensitive(next);
        self.back
            .set_sensitive(!matches!(page, Page::Welcome | Page::Printing));
        self.select_all.set_sensitive(!self.pictures.all_chosen());
        self.clear_all.set_sensitive(self.pictures.any_chosen());
        let default = if next { &self.next } else { &self.back };
        self.window.set_default_widget(Some(default));
    }

    fn go_back(self: &Rc<Self>) {
        self.show_page(match self.page.get() {
            Page::Printer if !self.is_one() => Page::Pictures,
            Page::Layout => Page::Printer,
            Page::Done => Page::Layout,
            _ => Page::Welcome,
        });
    }

    fn go_on(self: &Rc<Self>) {
        match self.page.get() {
            Page::Welcome if !self.is_one() => self.show_page(Page::Pictures),
            Page::Welcome | Page::Pictures => self.show_page(Page::Printer),
            Page::Printer => self.show_page(Page::Layout),
            Page::Layout => {
                let this = self.clone();
                glib::spawn_future_local(async move { this.print().await });
            }
            Page::Printing => {}
            Page::Done => self.window.close(),
        }
    }

    /// Load the pictures for the screen, one after another. Those that aren't any are left out.
    async fn load(self: &Rc<Self>) {
        for path in &self.files {
            let from = path.clone();
            let loaded = gio::spawn_blocking(move || Pixels::load(&from, ON_SCREEN)).await;
            // Closed.
            if !self.window.is_visible() {
                return;
            }
            match loaded {
                Ok(Some(pixels)) => self.pictures.add(path.clone(), pixels.picture(path)),
                _ => self.left_out.set_visible(true),
            }
        }
        self.loaded.set(true);
        if !self.is_one() && self.page.get() == Page::Printer {
            self.show_page(Page::Pictures);
        }
    }

    /// Whether there's a single picture to print, which XP doesn't let be chosen. With none, it shows
    /// that there are none.
    fn is_one(&self) -> bool {
        let count = if self.loaded.get() {
            self.pictures.len()
        } else {
            self.files.len()
        };
        count == 1
    }

    async fn find_printers(self: &Rc<Self>) {
        let (printers, default) = print::printers().await;
        let mut names: Vec<&str> = printers.iter().map(|p| p.name.as_str()).collect();
        if names.is_empty() {
            // XP's is blank, where GTK's would say "(None)".
            names.push("");
        }
        // The one that was chosen, if it's still there.
        let chosen = self.chosen_printer().map(|p| p.name);
        let at = chosen.and_then(|name| printers.iter().position(|p| p.name == name));
        let at = at.unwrap_or(default) as u32;
        let model = gtk::StringList::new(&names);
        self.printers.replace(printers);
        self.printer.set_model(Some(&model));
        self.printer.set_selected(at);
        self.show_printer();
        self.update_buttons();
    }

    fn chosen_printer(&self) -> Option<Printer> {
        let at = self.printer.selected() as usize;
        self.printers.borrow().get(at).cloned()
    }

    /// Show the printer's paper, on its page and as the preview's shape.
    fn show_printer(self: &Rc<Self>) {
        let printer = self.chosen_printer();
        self.preferences.set_sensitive(printer.is_some());
        self.no_printer.set_visible(printer.is_none());
        for label in &self.paper {
            label.set_visible(printer.is_some());
        }
        if let Some(printer) = printer {
            self.paper[1].set_text(&printer.paper_name());
            let paper = printer.paper;
            let scale =
                (f64::from(PREVIEW.0) / paper.width).min(f64::from(PREVIEW.1) / paper.height);
            let side = |inches: f64| (inches * scale).round() as i32;
            self.preview
                .set_size_request(side(paper.width), side(paper.height));
            self.preview.queue_draw();
        }
    }

    fn uses(&self) -> usize {
        self.uses.text().parse().unwrap_or(1).max(1)
    }

    /// The first page, on white in a dark edge.
    fn draw_preview(
        &self,
        cr: &cairo::Context,
        width: i32,
        height: i32,
    ) -> Result<(), cairo::Error> {
        let Some(Printer { paper, .. }) = self.chosen_printer() else {
            return Ok(());
        };
        set_color(cr, 0x40_4040);
        cr.paint()?;
        let (width, height) = (f64::from(width - 2), f64::from(height - 2));
        cr.translate(1.0, 1.0);
        set_color(cr, 0xFF_FFFF);
        cr.rectangle(0.0, 0.0, width, height);
        cr.fill_preserve()?;
        cr.clip();
        let layout = self.layouts.chosen();
        let pictures = self.pictures.chosen();
        let scale = (width / paper.width, height / paper.height);
        let pages = photo_layouts::pages(pictures.len(), self.uses(), layout.per_page());
        if let Some(first) = pages.first() {
            for (&i, place) in first.iter().zip(layout.places(&paper)) {
                layout.draw(cr, &pictures[i].1, place, scale, true)?;
            }
        }
        if !layout.fits(&paper) {
            // What can be printed on.
            let page = paper.printable;
            let (left, top) = ((page.x * scale.0).floor(), (page.y * scale.1).floor());
            let right = ((page.x + page.width) * scale.0).ceil();
            let bottom = ((page.y + page.height) * scale.1).ceil();
            set_color(cr, 0xB4_B4B4);
            cr.set_line_width(1.0);
            cr.rectangle(left + 0.5, top + 0.5, right - left, bottom - top);
            cr.stroke()?;
        }
        Ok(())
    }

    async fn print(self: &Rc<Self>) {
        let Some(printer) = self.chosen_printer() else {
            return;
        };
        let pictures = self.pictures.chosen();
        let files: Vec<_> = pictures
            .iter()
            .map(|(path, picture)| (path.clone(), picture.name.clone()))
            .collect();
        let layout = self.layouts.chosen();
        let pages = photo_layouts::pages(files.len(), self.uses(), layout.per_page());
        let (count, places) = (pages.len(), pages.iter().map(Vec::len).sum::<usize>());
        let to = glib::user_runtime_dir().join(format!(
            "winxp-photos-{}-{}.pdf",
            std::process::id(),
            glib::monotonic_time()
        ));
        let job = Job {
            files,
            pages,
            layout,
            paper: printer.paper.clone(),
            to: to.clone(),
        };

        let progress = Arc::new(Progress::default());
        self.job.replace(Some(progress.clone()));
        fill(&self.blocks, BAR, 0, 1);
        self.doing.set_text("Getting ready to print...");
        self.show_page(Page::Printing);
        let ticking = glib::timeout_add_local(Duration::from_millis(30), {
            let (this, progress) = (Rc::downgrade(self), progress.clone());
            move || {
                let Some(this) = this.upgrade() else {
                    return glib::ControlFlow::Break;
                };
                let page = progress.page.load(Ordering::Relaxed);
                if page > 0 {
                    let doing = format!("Printing page {page} of {count}...");
                    this.doing.set_text(&doing);
                }
                fill(
                    &this.blocks,
                    BAR,
                    progress.drawn.load(Ordering::Relaxed),
                    places,
                );
                glib::ControlFlow::Continue
            }
        });
        let drawn = gio::spawn_blocking({
            let progress = progress.clone();
            move || job.draw(&progress)
        })
        .await
        .unwrap_or_else(|_| Err("An internal error occurred.".to_owned()));
        self.answered().await;
        // From here on it's too late to cancel, and XP then says that it's printed.
        let stopped = progress.stopped.load(Ordering::Relaxed);
        let printed = match drawn {
            Ok(()) if !stopped => print::send(&printer, TITLE, &to).await,
            other => other,
        };
        self.answered().await;
        let _ = std::fs::remove_file(&to);
        ticking.remove();
        self.job.take();
        if let Err(why) = &printed {
            log!("cannot print the pictures: {why}");
            let why = format!(
                "The following error occurred while the wizard was attempting to print your \
                 pictures:   \n\n{why}"
            );
            message_box::told(self.window.upcast_ref(), ERROR, &why, "dialog-error").await;
        }
        self.outcome.set_text(if printed.is_ok() && !stopped {
            "You have successfully printed your pictures."
        } else {
            "You have completed the Photo Printing Wizard.  One or more pictures might not have \
             printed correctly."
        });
        self.show_page(Page::Done);
    }

    /// Until it isn't asking whether to cancel.
    async fn answered(&self) {
        while self.asking.get() {
            glib::timeout_future(Duration::from_millis(50)).await;
        }
    }

    /// Whether to cancel the printing, which waits for the answer.
    fn ask_to_cancel(self: &Rc<Self>) {
        let Some(job) = self.job.borrow().clone() else {
            return;
        };
        if self.asking.replace(true) {
            return;
        }
        job.held.store(true, Ordering::Relaxed);
        let this = self.clone();
        glib::spawn_future_local(async move {
            let cancel = message_box::warned_yes(
                this.window.upcast_ref(),
                "Cancel printing of your pictures?",
                "Are you sure you want to cancel the printing of your pictures?",
            )
            .await;
            if cancel {
                job.stopped.store(true, Ordering::Relaxed);
            }
            job.held.store(false, Ordering::Relaxed);
            this.asking.set(false);
        });
    }
}

/// The spin box's arrows: one more or less, from 1 to 15.
fn step_uses(uses: &gtk::Entry, by: isize) {
    let now = uses.text().parse::<usize>().unwrap_or(1);
    let to = now.saturating_add_signed(by).clamp(1, MOST_USES);
    uses.grab_focus_without_selecting();
    uses.set_text(&to.to_string());
    uses.select_region(0, -1);
}

/// Whether the session's country measures in centimetres.
fn is_metric() -> bool {
    // _NL_MEASUREMENT_MEASUREMENT, the first of LC_MEASUREMENT's items: one byte, 2 for inches.
    const MEASUREMENT: libc::nl_item = libc::LC_MEASUREMENT << 16;
    // SAFETY: GTK has called setlocale, and nl_langinfo's pointer is to at least that byte.
    unsafe { *libc::nl_langinfo(MEASUREMENT) != 2 }
}

/// A picture's pixels, which unlike a pixbuf can come from another thread.
struct Pixels {
    bytes: glib::Bytes,
    size: (i32, i32),
    stride: i32,
    alpha: bool,
}

impl Pixels {
    /// A picture upright, no side of it longer than `most`.
    fn load(path: &Path, most: i32) -> Option<Self> {
        let pixbuf = load(path, most)
            .inspect_err(|e| log!("cannot load {}: {e}", path.display()))
            .ok()?;
        Some(Pixels {
            bytes: pixbuf.read_pixel_bytes(),
            size: (pixbuf.width(), pixbuf.height()),
            stride: pixbuf.rowstride(),
            alpha: pixbuf.has_alpha(),
        })
    }

    fn picture(self, path: &Path) -> Picture {
        let (width, height) = self.size;
        Picture {
            name: name_of(path),
            pixbuf: Pixbuf::from_bytes(
                &self.bytes,
                Colorspace::Rgb,
                self.alpha,
                8,
                width,
                height,
                self.stride,
            ),
        }
    }
}

fn load(path: &Path, most: i32) -> Result<Pixbuf, glib::Error> {
    let bigger = Pixbuf::file_info(path).is_some_and(|(_, w, h)| w.max(h) > most);
    let pixbuf = if bigger {
        Pixbuf::from_file_at_size(path, most, most)?
    } else {
        Pixbuf::from_file(path)?
    };
    Ok(pixbuf.apply_embedded_orientation().unwrap_or(pixbuf))
}

fn name_of(path: &Path) -> String {
    path.file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

impl Job {
    /// Draw the pages, until it's stopped.
    fn draw(&self, progress: &Progress) -> Result<(), String> {
        let why = |e: cairo::Error| e.to_string();
        // PDF's unit is a point.
        let scale = 72.0;
        let size = (self.paper.width * scale, self.paper.height * scale);
        let pdf = cairo::PdfSurface::new(size.0, size.1, &self.to).map_err(why)?;
        let cr = cairo::Context::new(&pdf).map_err(why)?;
        let places = self.layout.places(&self.paper);
        // The last picture loaded: often the next one too.
        let mut last: Option<(usize, Picture)> = None;
        for (number, page) in self.pages.iter().enumerate() {
            progress.page.store(number + 1, Ordering::Relaxed);
            for (&i, &place) in page.iter().zip(&places) {
                while progress.held.load(Ordering::Relaxed) {
                    std::thread::sleep(Duration::from_millis(20));
                }
                if progress.stopped.load(Ordering::Relaxed) {
                    return Ok(());
                }
                if last.as_ref().is_none_or(|(at, _)| *at != i) {
                    let (path, name) = &self.files[i];
                    // Cropped, it's bigger than its place: by as much as a panorama may be.
                    let most = (place.width.max(place.height) * DPI * 2.0) as i32;
                    let pixbuf = load(path, most).map_err(|e| {
                        format!(
                            "The following error occurred while the wizard was working with the \
                             picture named {name}:   \n\n{e}"
                        )
                    })?;
                    let name = name.clone();
                    last = Some((i, Picture { name, pixbuf }));
                }
                if let Some((_, picture)) = &last {
                    self.layout
                        .draw(&cr, picture, place, (scale, scale), false)
                        .map_err(why)?;
                }
                progress.drawn.fetch_add(1, Ordering::Relaxed);
            }
            cr.show_page().map_err(why)?;
        }
        pdf.finish();
        pdf.status().map_err(why)
    }
}
