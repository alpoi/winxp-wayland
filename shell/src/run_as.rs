//! XP's Run As, from a program's shortcut: as whom to run it. Each control is at its place and
//! size in the 378x289 client area (`xp.sh probe windows`, scenes `run-as*`).
//!
//! - The current user, protected: XP takes the user's rights from the program, which then can
//!   write nowhere, nor read the user's own folder or stop other programs. Here bubblewrap does
//!   that, and keeps it from D-Bus, through which it could start others.
//! - Another user: `su` checks the password and starts the program, which gets into the session
//!   until logoff, as XP's does.

use std::cell::Cell;
use std::fs::File;
use std::io::{self, Write};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use gtk::prelude::*;
use gtk::{gdk, gio, glib};

use crate::{dialogs, message_box, usage, user_box};

/// How often to look whether `su` asks for the password, and how many times at most: 5 s.
const ASK_CHECK: Duration = Duration::from_millis(20);
const ASK_CHECKS: u32 = 250;
/// The accounts of people, as systemd has them.
const PEOPLE: std::ops::RangeInclusive<u32> = 1000..=60000;

/// Open the dialog for `app`. The `owner`, the desktop, gets the keyboard once it closes.
pub fn open(owner: Option<&gtk::Window>, app: &gio_unix::DesktopAppInfo) {
    let window = gtk::ApplicationWindow::builder()
        .title("Run As")
        .resizable(false)
        .build();
    window.set_application(gio::Application::default().and_downcast_ref::<gtk::Application>());
    window.add_css_class("run-as");
    dialogs::keep_access_keys(&window, message_box::by_keyboard());
    dialogs::keep_focus(&window, message_box::by_keyboard());
    message_box::follow_input(&window);

    let fixed = gtk::Fixed::new();
    fixed.set_size_request(378, 289);
    let put = |widget: &gtk::Widget, x: i32, y: i32, width: i32, height: i32| {
        widget.set_size_request(width, height);
        fixed.put(widget, x.into(), y.into());
    };
    let label = |text: &str, x: i32, y: i32| {
        let label = gtk::Label::with_mnemonic(text);
        label.set_xalign(0.0);
        label.set_yalign(0.0);
        put(label.upcast_ref(), x, y, -1, -1);
        label
    };
    let button = |text: &str, x: i32, y: i32, width: i32, height: i32| {
        let button = gtk::Button::with_mnemonic(text);
        put(button.upcast_ref(), x, y, width, height);
        button
    };
    let key = dialogs::static_icon("winxp-run-as", true);
    fixed.put(&key, 11.0, 11.0);
    let question = "Which user account do you want to use to run this program?";
    label(question, 53, 24);

    let me = glib::user_name().to_string_lossy().into_owned();
    let account = format!("{}\\{me}", glib::host_name()).replace('_', "__");
    let current = gtk::CheckButton::with_mnemonic(&format!("_Current user ({account})"));
    put(current.upcast_ref(), 12, 54, -1, 21);
    let protect = gtk::CheckButton::new();
    protect.add_css_class("protect");
    // Broken where XP wraps it in its 342px.
    let about = gtk::Label::with_mnemonic(
        "_Protect my computer and data from unauthorized program activity\n\n\
         This option can prevent computer viruses from harming your\n\
         computer or personal data, but selecting it might cause the program\n\
         to function improperly.",
    );
    about.set_xalign(0.0);
    about.set_mnemonic_widget(Some(&protect));
    protect.set_child(Some(&about));
    put(protect.upcast_ref(), 29, 78, -1, -1);
    let other = gtk::CheckButton::with_mnemonic("The _following user:");
    other.set_group(Some(&current));
    put(other.upcast_ref(), 11, 164, -1, 21);
    current.set_active(true);
    protect.set_active(true);

    let accounts = accounts(&std::fs::read_to_string("/etc/passwd").unwrap_or_default());
    let (combo, user) = user_box::new(&accounts, (182, 22));
    user.set_activates_default(true);
    let password = gtk::Entry::builder()
        .visibility(false)
        .activates_default(true)
        .build();
    password.add_css_class("password");
    let user_label = label("_User name:", 30, 198);
    user_label.set_mnemonic_widget(Some(&user));
    fixed.put(&combo, 135.0, 195.0);
    // For the users of a domain: grayed without one.
    let find = button("_...", 323, 195, 19, 21);
    find.add_css_class("find");
    find.set_sensitive(false);
    let password_label = label("_Password:", 30, 226);
    password_label.set_mnemonic_widget(Some(&password));
    put(password.upcast_ref(), 135, 223, 182, 20);
    let ok = button("OK", 209, 255, 75, 23);
    let cancel = button("Cancel", 288, 255, 75, 23);

    let choose = {
        let (protect, user) = (protect.downgrade(), user.downgrade());
        let others: Vec<glib::WeakRef<gtk::Widget>> = [
            user_label.upcast_ref::<gtk::Widget>(),
            &combo,
            password_label.upcast_ref(),
            password.upcast_ref(),
        ]
        .map(|w| w.downgrade())
        .into();
        move |other: &gtk::CheckButton| {
            let chosen = other.is_active();
            if let Some(protect) = protect.upgrade() {
                protect.set_sensitive(!chosen);
            }
            for widget in others.iter().filter_map(glib::WeakRef::upgrade) {
                widget.set_sensitive(chosen);
            }
            // Its text selected.
            if let Some(user) = user.upgrade().filter(|_| chosen) {
                user.grab_focus();
            }
        }
    };
    choose(&other);
    other.connect_toggled(choose);

    // Whether the desktop gets the keyboard as this closes: not while an error may follow.
    let gives_back = Rc::new(Cell::new(true));
    ok.connect_clicked({
        let window = window.downgrade();
        let gives_back = gives_back.clone();
        let owner = owner.map(|owner| owner.downgrade());
        let app = app.clone();
        let (user, password) = (user.downgrade(), password.downgrade());
        let (current, protect) = (current.downgrade(), protect.downgrade());
        move |_| {
            let (Some(window), Some(current), Some(protect)) =
                (window.upgrade(), current.upgrade(), protect.upgrade())
            else {
                return;
            };
            let (Some(user), Some(password)) = (user.upgrade(), password.upgrade()) else {
                return;
            };
            let (current, protect) = (current.is_active(), protect.is_active());
            let (user, password) = (user.text(), password.text());
            gives_back.set(current);
            window.close();
            if current {
                if protect {
                    run_protected(&app);
                } else {
                    usage::launch(&app);
                }
                return;
            }
            let owner = owner.clone();
            let app = app.clone();
            glib::spawn_future_local(async move {
                let owner = owner.and_then(|owner| owner.upgrade());
                if run_as(&app, &user, &password).await {
                    usage::count(&app);
                    if let Some(owner) = owner {
                        message_box::give_keyboard(&owner);
                    }
                    return;
                }
                let why = "Unable to log on:\n\n\
                           Logon failure: unknown user name or bad password.";
                // By the program's own name, whatever its shortcut's. XP then asks again, from the
                // start.
                let title = usage::installed(&app).map_or(app.name(), |app| app.name());
                message_box::file_error(None, &title, why, move || {
                    open(owner.as_ref(), &app);
                });
            });
        }
    });
    // Enter presses OK on these too, where GTK's would choose them.
    for choice in [&current, &protect, &other] {
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let ok = ok.downgrade();
        keys.connect_key_pressed(move |_, key, _, _| match ok.upgrade() {
            Some(ok) if matches!(key, gdk::Key::Return | gdk::Key::KP_Enter) => {
                ok.emit_clicked();
                glib::Propagation::Stop
            }
            _ => glib::Propagation::Proceed,
        });
        choice.add_controller(keys);
    }
    cancel.connect_clicked({
        let window = window.downgrade();
        move |_| {
            if let Some(window) = window.upgrade() {
                window.close();
            }
        }
    });
    dialogs::close_on_escape(&window);
    window.connect_unmap({
        let owner = owner.map(|owner| owner.downgrade());
        move |_| {
            let owner = owner.as_ref().and_then(|owner| owner.upgrade());
            if let Some(owner) = owner.filter(|_| gives_back.get()) {
                message_box::give_keyboard(&owner);
            }
        }
    });

    window.set_child(Some(&fixed));
    window.set_default_widget(Some(&ok));
    window.present();
    current.grab_focus();
    // labwc places it by its ID (compositor/labwc/rc.xml).
    if let Some(toplevel) = window
        .surface()
        .and_downcast::<gdk4_wayland::WaylandToplevel>()
    {
        toplevel.set_application_id("winxp-run-as");
    }
}

/// Who can be chosen, from the text of /etc/passwd: the administrator, then the people, by name,
/// who can log on.
fn accounts(passwd: &str) -> Vec<String> {
    let mut people = Vec::new();
    let mut administrator = None;
    for line in passwd.lines() {
        let fields: Vec<&str> = line.split(':').collect();
        let &[name, _, uid, _, _, _, shell] = fields.as_slice() else {
            continue;
        };
        let barred = shell.ends_with("/nologin") || shell.ends_with("/false");
        match uid.parse() {
            Ok(0) if administrator.is_none() => administrator = Some(name.to_owned()),
            Ok(uid) if PEOPLE.contains(&uid) && !barred => people.push(name.to_owned()),
            _ => {}
        }
    }
    people.sort_by_key(|name| name.to_lowercase());
    administrator.into_iter().chain(people).collect()
}

/// The words of the command that starts `app` without files, its program by its whole path. That
/// leads out of the user's folder, which others can't read, where a profile's programs are links.
fn command(app: &gio_unix::DesktopAppInfo) -> Option<Vec<String>> {
    let line = app.commandline()?;
    let icon = app.string("Icon").map(String::from);
    let mut words = expand(line.to_str()?, &app.name(), icon.as_deref())?;
    if app.boolean("Terminal") {
        let terminal = usage::terminal()?.executable()?.to_str()?.to_owned();
        words.splice(0..0, [terminal, "-e".to_owned()]);
    }
    let program = glib::find_program_in_path(words.first()?)?;
    let folder = program.parent()?.canonicalize().ok()?;
    let program = folder.join(program.file_name()?);
    words[0] = program.to_str()?.to_owned();
    Some(words)
}

/// The words of a desktop entry's Exec, its field codes filled in for no files.
fn expand(exec: &str, name: &str, icon: Option<&str>) -> Option<Vec<String>> {
    let mut words = Vec::new();
    for word in glib::shell_parse_argv(exec).ok()? {
        let word = word.to_str()?;
        match word {
            "%i" => words.extend(
                icon.into_iter()
                    .flat_map(|icon| ["--icon".to_owned(), icon.to_owned()]),
            ),
            "%c" => words.push(name.to_owned()),
            _ => {
                let mut out = String::new();
                let mut chars = word.chars();
                while let Some(c) = chars.next() {
                    match c {
                        '%' => match chars.next() {
                            Some('%') => out.push('%'),
                            Some('c') => out.push_str(name),
                            _ => {}
                        },
                        c => out.push(c),
                    }
                }
                // Nothing is left of a file's own word.
                if !out.is_empty() || word.is_empty() {
                    words.push(out);
                }
            }
        }
    }
    Some(words)
}

/// Start `app` where it can do no harm: everything is there to read but the user's folder, and
/// only scratch space to write to, which goes with it.
fn run_protected(app: &gio_unix::DesktopAppInfo) {
    let Some(command) = command(app) else {
        log!("cannot tell what runs {}", app.name());
        return;
    };
    let home = glib::home_dir();
    let runtime = glib::user_runtime_dir();
    let mut args: Vec<PathBuf> = Vec::new();
    let mut arg = |words: &[&Path]| args.extend(words.iter().map(|w| w.to_path_buf()));
    let root = Path::new("/");
    arg(&["bwrap", "--unshare-pid", "--ro-bind"].map(Path::new));
    arg(&[root, root]);
    arg(&["--dev-bind", "/dev", "/dev", "--proc", "/proc"].map(Path::new));
    arg(&["--tmpfs", "/dev/shm", "--tmpfs", "/tmp", "--ro-bind-try"].map(Path::new));
    arg(&["/tmp/.X11-unix", "/tmp/.X11-unix"].map(Path::new));
    arg(&[Path::new("--tmpfs"), &home]);
    arg(&[Path::new("--remount-ro"), &home]);
    // The system's D-Bus, which turns the computer off, among others.
    arg(&["--tmpfs", "/run/dbus"].map(Path::new));
    // Of the session, only its screen, its sound and winxp-session's own files.
    arg(&[Path::new("--tmpfs"), &runtime]);
    let ours = std::fs::read_dir(&runtime).into_iter().flatten();
    let ours = ours
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            name.starts_with("winxp-") || name == "pulse" || name == "pipewire-0"
        });
    for path in ours.chain([wayland_socket()]) {
        arg(&[Path::new("--ro-bind"), &path, &path]);
    }
    arg(&[
        "--unsetenv",
        "DBUS_SESSION_BUS_ADDRESS",
        "--chdir",
        "/",
        "--",
    ]
    .map(Path::new));
    args.extend(command.iter().map(PathBuf::from));
    let args: Vec<_> = args.iter().map(|a| a.as_os_str()).collect();
    match gio::Subprocess::newv(&args, gio::SubprocessFlags::NONE) {
        Ok(_) => usage::count(app),
        Err(e) => log!("cannot run {} protected: {e}", app.name()),
    }
}

/// The compositor's socket, by its whole path.
fn wayland_socket() -> PathBuf {
    let name = std::env::var_os("WAYLAND_DISPLAY").unwrap_or_else(|| "wayland-0".into());
    glib::user_runtime_dir().join(name)
}

/// Start `app` as `user`, if that's their password.
async fn run_as(app: &gio_unix::DesktopAppInfo, user: &str, password: &str) -> bool {
    let Some(command) = command(app) else {
        log!("cannot tell what runs {}", app.name());
        return false;
    };
    // An option's place is not a user's.
    if user.is_empty() || user.starts_with('-') || password.contains('\n') {
        return false;
    }
    match log_on(&command, user, password).await {
        Ok(done) => done,
        Err(e) => {
            log!("cannot run {} as {user}: {e}", app.name());
            false
        }
    }
}

/// A new terminal: its own end, and the one for a program.
fn terminal() -> io::Result<(File, OwnedFd)> {
    let (mut ours, mut theirs) = (-1, -1);
    let (name, modes, size) = (
        std::ptr::null_mut(),
        std::ptr::null_mut(),
        std::ptr::null_mut(),
    );
    // SAFETY: it writes the two descriptors, which are then nobody else's, and takes null for
    // the rest.
    unsafe {
        if libc::openpty(&mut ours, &mut theirs, name, modes, size) != 0 {
            return Err(io::Error::last_os_error());
        }
        for end in [ours, theirs] {
            libc::fcntl(end, libc::F_SETFD, libc::FD_CLOEXEC);
        }
        Ok((File::from_raw_fd(ours), OwnedFd::from_raw_fd(theirs)))
    }
}

/// Whether a terminal shows what's typed, so nobody is reading a password.
fn echoes(terminal: &File) -> bool {
    // SAFETY: the descriptor is open, and tcgetattr fills in the modes when it succeeds.
    unsafe {
        let mut modes = std::mem::zeroed::<libc::termios>();
        libc::tcgetattr(terminal.as_raw_fd(), &mut modes) == 0 && modes.c_lflag & libc::ECHO != 0
    }
}

/// Have `su` run `command` as `user`. It reads the password from a terminal alone, and drops what
/// was typed before it asks. The shell it starts says so, and waits until the user is let into the
/// session. False if it never starts.
async fn log_on(
    command: &[String],
    user: &str,
    password: &str,
) -> Result<bool, Box<dyn std::error::Error>> {
    let quoted = |text: &Path| glib::shell_quote(text).to_string_lossy().into_owned();
    let runtime = glib::user_runtime_dir();
    let words: Vec<String> = command.iter().map(|w| quoted(Path::new(w))).collect();
    let script = format!(
        "echo ready; read -r _; echo; \
         unset XDG_RUNTIME_DIR XDG_CONFIG_HOME XDG_DATA_HOME XDG_STATE_HOME XDG_CACHE_HOME \
         DBUS_SESSION_BUS_ADDRESS; \
         export WAYLAND_DISPLAY={} PULSE_SERVER=unix:{}; \
         cd; exec {} </dev/null >&2",
        quoted(&wayland_socket()),
        quoted(&runtime.join("pulse/native")),
        words.join(" "),
    );
    let (mut typed, input) = terminal()?;
    let launcher = gio::SubprocessLauncher::new(gio::SubprocessFlags::STDOUT_PIPE);
    launcher.take_stdin_fd(Some(input));
    let args = ["su", "-s", "/bin/sh", "-c", &script, user].map(std::ffi::OsStr::new);
    let su = launcher.spawn(&args)?;
    let output = su.stdout_pipe().ok_or("su has no output")?;
    for _ in 0..ASK_CHECKS {
        if !echoes(&typed) {
            break;
        }
        glib::timeout_future(ASK_CHECK).await;
    }
    writeln!(typed, "{password}")?;
    let output = gio::DataInputStream::new(&output);
    let line = output
        .read_line_utf8_future(glib::Priority::DEFAULT)
        .await?;
    if line.is_none_or(|line| line != "ready") {
        return Ok(false);
    }
    let_in(user).await;
    writeln!(typed)?;
    // It reads that before the terminal goes.
    output
        .read_line_utf8_future(glib::Priority::DEFAULT)
        .await?;
    Ok(true)
}

/// Let `user`'s programs reach the session's screen and sound.
async fn let_in(user: &str) {
    let runtime = glib::user_runtime_dir();
    let pulse = runtime.join("pulse");
    for (rights, paths) in [
        ("x", [runtime, pulse.clone()]),
        ("rw", [wayland_socket(), pulse.join("native")]),
    ] {
        let rule = format!("u:{user}:{rights}");
        let mut args: Vec<_> = ["setfacl", "-m", &rule].map(std::ffi::OsStr::new).into();
        args.extend(paths.iter().filter(|p| p.exists()).map(|p| p.as_os_str()));
        let set = gio::Subprocess::newv(&args, gio::SubprocessFlags::NONE);
        let done = match set {
            Ok(set) => set.wait_check_future().await,
            Err(e) => Err(e),
        };
        if let Err(e) = done {
            log!("cannot let {user} into the session: {e}");
        }
    }
    if std::env::var_os("DISPLAY").is_some()
        && let Err(e) = let_in_x11(user)
    {
        log!("cannot let {user} use X11: {e}");
    }
}

/// `xhost +si:localuser:USER`.
fn let_in_x11(user: &str) -> Result<(), Box<dyn std::error::Error>> {
    use x11rb::protocol::xproto::{ConnectionExt, Family, HostMode};
    let (x11, _) = x11rb::connect(None)?;
    let who = format!("localuser\0{user}");
    x11.change_hosts(HostMode::INSERT, Family::SERVER_INTERPRETED, who.as_bytes())?
        .check()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn people_and_the_administrator() {
        let passwd = "root:x:0:0:System administrator:/root:/bin/bash\n\
                      messagebus:x:4:4::/run/dbus:/bin/nologin\n\
                      zoe:x:1000:100::/home/zoe:/bin/bash\n\
                      Abe:x:1001:100::/home/abe:/bin/zsh\n\
                      ftp:x:1002:100::/srv:/run/current-system/sw/bin/nologin\n\
                      nixbld1:x:30001:30000::/var/empty:/bin/nologin\n\
                      nobody:x:65534:65534::/var/empty:/bin/sh\n";
        assert_eq!(accounts(passwd), ["root", "Abe", "zoe"]);
    }

    #[test]
    fn field_codes_without_files() {
        let words = |exec| expand(exec, "My App", Some("app")).unwrap();
        assert_eq!(words("app %U"), ["app"]);
        assert_eq!(words("app --file=%f 100%%"), ["app", "--file=", "100%"]);
        assert_eq!(
            words("app %i -T %c"),
            ["app", "--icon", "app", "-T", "My App"]
        );
        assert_eq!(words("sh -c \"a b\" ''"), ["sh", "-c", "a b", ""]);
    }
}
