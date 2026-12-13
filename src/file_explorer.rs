use std::{
    cmp::Ordering,
    io::Result,
    path::{Path, PathBuf},
    sync::Arc,
};

use ratatui::widgets::WidgetRef;

use crate::{Theme, input::Input, widget::Renderer};

mod builder;
mod file;

pub use builder::FileExplorerBuilder;
pub use file::File;

type Filter = dyn Fn(File) -> Option<File> + Send + Sync + 'static;
type Sort = dyn Fn(&File, &File) -> Ordering + Send + Sync + 'static;

/// A file explorer that allows browsing and selecting files and directories.
///
/// The `FileExplorer` struct represents a file explorer widget that can be used to navigate
/// through the file system.
/// You can obtain a renderable widget from it with the [`widget`](FileExplorer::widget) method.
/// It provides methods for handling user input from [crossterm](https://crates.io/crates/crossterm),
/// [termion](https://crates.io/crates/termion) and [termwiz](https://crates.io/crates/termwiz) or your own backend (depending on what feature is enabled).
///
/// # Examples
///
/// Creating a new `FileExplorer` widget:
///
/// ```no_run
/// # use ratatui_explorer::FileExplorer;
/// let file_explorer = FileExplorer::new().unwrap();
/// let widget = file_explorer.widget();
/// ```
///
/// Handling user input:
///
/// ```no_run
/// # fn get_event() -> ratatui_explorer::Input {
/// #   unimplemented!()
/// # }
/// # use ratatui_explorer::FileExplorer;
/// let mut file_explorer = FileExplorer::new().unwrap();
/// let event = get_event(); // Get the event from the terminal (with crossterm, termion or termwiz)
/// file_explorer.handle(event).unwrap();
/// ```
///
/// Accessing information about the current file selected and/or the current working directory:
///
/// ```no_run
/// # use ratatui_explorer::FileExplorer;
/// let file_explorer = FileExplorer::new().unwrap();
///
/// let current_file = file_explorer.current().unwrap();
/// let current_working_directory = file_explorer.cwd();
/// println!("Current Directory: {}", current_working_directory.display());
/// println!("Name: {}", current_file.name);
/// ```
#[derive(Clone, educe::Educe)]
#[educe(Debug, PartialEq, Eq, Hash)]
pub struct FileExplorer {
    cwd: PathBuf,
    files: Vec<File>,
    selected: usize,
    show_hidden: bool,
    show_parent: bool,
    theme: Theme,
    #[educe(Debug(ignore), PartialEq(ignore), Hash(ignore))]
    filter: Option<Arc<Filter>>,
    #[educe(Debug(ignore), PartialEq(ignore), Hash(ignore))]
    sort: Option<Arc<Sort>>,
}

impl FileExplorer {
    /// Creates a new instance of `FileExplorer`.
    ///
    /// This method initializes a `FileExplorer` with the current working directory.
    /// By default, hidden files are not shown.
    ///
    /// You can use the [`FileExplorerBuilder`](FileExplorerBuilder) to create a `FileExplorer` with a custom working
    /// directory, theme, and other options. See its documentation for more information.
    ///
    /// # Errors
    ///
    /// Will return `Err` if the current working directory can not be listed.
    /// See [`current_dir`](https://doc.rust-lang.org/stable/std/env/fn.current_dir.html) for more information.
    ///
    /// # Examples
    /// Suppose you have this tree file and your current working directory is `/Documents`:
    /// ```plaintext
    /// /
    /// ├── .git
    /// └── Documents  <- current working directory
    ///     ├── passport.png
    ///     └── resume.pdf
    /// ```
    /// You can create a new `FileExplorer` like this:
    /// ```no_run
    /// # use ratatui_explorer::FileExplorer;
    /// let file_explorer = FileExplorer::new().unwrap();
    /// assert_eq!(file_explorer.cwd().display().to_string(), "/Documents");
    /// ```
    pub fn new() -> Result<FileExplorer> {
        let cwd = std::env::current_dir()?;
        let files = Self::get_files(&cwd, false, true, None, None)?;
        let file_explorer = Self {
            cwd,
            files,
            selected: 0,
            show_hidden: false,
            show_parent: true,
            theme: Theme::new(),
            filter: None,
            sort: None,
        };

        Ok(file_explorer)
    }

    /// Build a ratatui widget to render the file explorer. The widget can then
    /// be rendered with [`Frame::render_widget`](https://docs.rs/ratatui/latest/ratatui/struct.Frame.html#method.render_widget)
    /// or [`FrameExt::render_widget_ref`](https://docs.rs/ratatui/latest/ratatui/widgets/trait.FrameExt.html#tymethod.render_widget_ref).
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use ratatui::{Terminal, backend::CrosstermBackend, widgets::FrameExt as _};
    /// use ratatui_explorer::FileExplorer;
    ///
    /// let mut file_explorer = FileExplorer::new().unwrap();
    ///
    /// let mut terminal = Terminal::new(CrosstermBackend::new(std::io::stdout())).unwrap();
    ///
    /// loop {
    ///     terminal.draw(|f| {
    ///         let widget = file_explorer.widget(); // Get the widget to render the file explorer
    ///         f.render_widget_ref(widget, f.area());
    ///     }).unwrap();
    ///
    ///     // ...
    /// }
    /// ```
    #[inline]
    #[must_use]
    pub const fn widget(&self) -> impl WidgetRef + '_ {
        Renderer(self)
    }

    /// Handles input from user and updates the state of the file explorer.
    /// The different inputs are interpreted as follows:
    /// - `Up`: Move the selection up.
    /// - `Down`: Move the selection down.
    /// - `Left`: Move to the parent directory.
    /// - `Right`: Move to the selected directory.
    /// - `Home`: Select the first entry.
    /// - `End`: Select the last entry.
    /// - `PageUp`: Scroll the selection up.
    /// - `PageDown`: Scroll the selection down.
    /// - `ToggleShowHidden`: Toggle between showing hidden files or not.
    /// - `ToggleShowParent`: Toggle between showing the parent directory (`../`) or not.
    /// - `None`: Do nothing.
    ///
    /// [`Input`](crate::input::Input) implement [`From<Event>`](https://doc.rust-lang.org/stable/std/convert/trait.From.html)
    /// for `Event` from [crossterm](https://docs.rs/crossterm/latest/crossterm/event/enum.Event.html),
    /// [termion](https://docs.rs/termion/latest/termion/event/enum.Event.html)
    /// and [termwiz](https://docs.rs/termwiz/latest/termwiz/input/enum.InputEvent.html) (`InputEvent` in the latter).
    /// Here, the [default bindings](https://docs.rs/ratatui-explorer/latest/ratatui_explorer/#bindings).
    ///
    /// # Errors
    ///
    /// Will return `Err` if the new current working directory can not be listed.
    ///
    /// # Examples
    ///
    /// Suppose you have this tree file, with `passport.png` selected inside `file_explorer`:
    /// ```plaintext
    /// /
    /// ├── .git
    /// └── Documents
    ///     ├── passport.png  <- selected
    ///     └── resume.pdf
    /// ```
    /// You can handle input like this:
    /// ```no_run
    /// # use ratatui_explorer::{FileExplorer, Input};
    /// let mut file_explorer = FileExplorer::new().unwrap();
    /// file_explorer.set_show_hidden(true);
    ///
    /// /* user select `password.png` */
    ///
    /// file_explorer.handle(Input::Down).unwrap();
    /// assert_eq!(file_explorer.current().unwrap().name, "resume.pdf");
    ///
    /// file_explorer.handle(Input::Up).unwrap();
    /// file_explorer.handle(Input::Up).unwrap();
    /// assert_eq!(file_explorer.current().unwrap().name, "../");
    ///
    /// file_explorer.handle(Input::Left).unwrap();
    /// assert_eq!(file_explorer.cwd().display().to_string(), "/");
    ///
    /// file_explorer.handle(Input::Right).unwrap();
    /// assert_eq!(file_explorer.cwd().display().to_string(), "/.git");
    /// ```
    pub fn handle<I: Into<Input>>(&mut self, input: I) -> Result<()> {
        const SCROLL_COUNT: usize = 12;

        let input = input.into();

        // Index of the last file, `0` if there is no file.
        let last = self.files.len().saturating_sub(1);

        match input {
            Input::Up => {
                self.selected = self.selected.wrapping_sub(1).min(last);
            }
            Input::Down => {
                // `max(1)` avoids a division by zero when there is no file.
                self.selected = (self.selected + 1) % self.files.len().max(1);
            }
            Input::Home => {
                self.selected = 0;
            }
            Input::End => {
                self.selected = last;
            }
            Input::PageUp => {
                self.selected = self.selected.saturating_sub(SCROLL_COUNT);
            }
            Input::PageDown => {
                self.selected = (self.selected + SCROLL_COUNT).min(last);
            }
            Input::Left => {
                let parent = self.cwd.parent();

                if let Some(parent) = parent {
                    let path = parent.to_path_buf();
                    self.set_cwd(path)?;
                }
            }
            Input::Right => {
                if let Some(file) = self.current()
                    && file.path.is_dir()
                {
                    let path = file.path.clone();
                    self.set_cwd(path)?;
                }
            }
            Input::ToggleShowHidden => self.set_show_hidden(!self.show_hidden)?,
            Input::ToggleShowParent => self.set_show_parent(!self.show_parent)?,
            Input::None => (),
        }

        Ok(())
    }

    /// Sets the current working directory of the file explorer.
    ///
    /// # Errors
    ///
    /// Will return `Err` if the directory `cwd` can not be listed.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// # use ratatui_explorer::FileExplorer;
    /// let mut file_explorer = FileExplorer::new().unwrap();
    ///
    /// file_explorer.set_cwd("/Documents").unwrap();
    /// assert_eq!(file_explorer.cwd().display().to_string(), "/Documents");
    /// ```
    #[inline]
    pub fn set_cwd<P: Into<PathBuf>>(&mut self, cwd: P) -> Result<()> {
        let cwd = cwd.into();
        self.files = Self::get_files(
            &cwd,
            self.show_hidden,
            self.show_parent,
            self.filter.as_ref(),
            self.sort.as_ref(),
        )?;

        self.cwd = cwd;
        self.selected = 0;

        Ok(())
    }

    /// Same as [`set_cwd`](FileExplorer::set_cwd) but will pre-select the file in the working directory.
    ///
    /// This method set the working directory to the parent directory of the provided file and select the file in the file explorer.
    /// You can also select a directory (eg. select `/Documents` inside `/`).
    ///
    /// # Examples
    /// Suppose you have this tree file:
    /// ```plaintext
    /// /
    /// ├── .git
    /// └── Documents
    ///     ├── passport.png
    ///     └── resume.pdf
    /// ```
    /// You can create a new `FileExplorer` selecting `passport.png` like this:
    /// ```no_run
    /// # use ratatui_explorer::FileExplorer;
    /// let mut file_explorer = FileExplorer::new().unwrap();
    /// file_explorer.set_working_file("/Documents/passport.png").unwrap();
    ///
    /// assert_eq!(file_explorer.cwd().display().to_string(), "/Documents");
    /// assert_eq!(file_explorer.current().unwrap().path.display().to_string(), "/Documents/passport.png");
    /// ```
    #[inline]
    pub fn set_working_file<P: Into<PathBuf>>(&mut self, working_file: P) -> Result<()> {
        let working_file = working_file.into();

        let cwd = working_file
            .parent()
            .map(|p| p.to_owned())
            .unwrap_or_else(|| working_file.clone());

        self.files = Self::get_files(
            &cwd,
            self.show_hidden,
            self.show_parent,
            self.filter.as_ref(),
            self.sort.as_ref(),
        )?;

        let selected_path = working_file;
        let selected = self
            .files
            .iter()
            .position(|file| file.path == selected_path)
            .unwrap_or_default();

        self.cwd = cwd;
        self.selected = selected;

        Ok(())
    }

    /// Sets whether hidden files should be shown in the file explorer.
    ///
    /// # Errors
    ///
    /// Will return `Err` if the current working directory can not be listed.
    ///
    /// # Examples
    ///
    /// Suppose you have this tree file:
    /// ```plaintext
    /// /
    /// ├── .git
    /// └── Documents
    ///     ├── passport.png
    ///     └── resume.pdf
    /// ```
    /// ```no_run
    /// # use ratatui_explorer::FileExplorerBuilder;
    /// let mut file_explorer = FileExplorerBuilder::build_with_working_dir("/").unwrap();
    /// assert_eq!(file_explorer.files().len(), 1); // Only /Documents is shown
    ///
    /// file_explorer.set_show_hidden(true).unwrap();
    /// assert_eq!(file_explorer.files().len(), 2); // /Documents and /.git are shown
    /// ```
    #[inline]
    pub fn set_show_hidden(&mut self, show_hidden: bool) -> Result<()> {
        self.show_hidden = show_hidden;
        self.files = Self::get_files(
            &self.cwd,
            show_hidden,
            self.show_parent,
            self.filter.as_ref(),
            self.sort.as_ref(),
        )?;
        self.selected = 0;

        Ok(())
    }

    /// Sets whether parent directory should be shown in the file explorer.
    ///
    /// # Errors
    ///
    /// Will return `Err` if the current working directory can not be listed.
    ///
    /// # Examples
    ///
    /// Suppose you have this tree file:
    /// ```plaintext
    /// /
    /// ├── .git
    /// └── Documents
    ///     ├── passport.png
    ///     └── resume.pdf
    /// ```
    /// ```no_run
    /// # use ratatui_explorer::FileExplorerBuilder;
    /// let mut file_explorer = FileExplorerBuilder::build_with_working_dir("/Documents").unwrap();
    /// assert_eq!(file_explorer.files().len(), 3); // ../, passport.png and resume.pdf are shown
    ///
    /// file_explorer.set_show_parent(false).unwrap();
    /// assert_eq!(file_explorer.files().len(), 2); // Only passport.png and resume.pdf are shown
    /// ```
    #[inline]
    pub fn set_show_parent(&mut self, show_parent: bool) -> Result<()> {
        self.show_parent = show_parent;
        self.files = Self::get_files(
            &self.cwd,
            self.show_hidden,
            show_parent,
            self.filter.as_ref(),
            self.sort.as_ref(),
        )?;
        self.selected = 0;

        Ok(())
    }

    /// Filters and maps the files in the `FileExplorer`.
    ///
    /// If not set, all files are shown. Hidden files are filtered **before** this
    /// filter will be apply.
    ///
    /// To remove the filter, use [`remove_filter_map`](FileExplorer::remove_filter_map).
    ///
    /// # Errors
    ///
    /// Will return `Err` if the current working directory can not be listed.
    ///
    ///  # Examples:
    ///
    /// ```no_run
    /// # use ratatui_explorer::FileExplorer;
    /// const SUPPORTED_FORMATS: [&str; 2] = ["wav", "mp3"];
    ///
    /// // A file explorer for browsing my favorite musics
    /// let mut music_file_explorer = FileExplorer::new().unwrap();
    /// music_file_explorer.set_filter_map(|file| {
    ///     let keep = match file.path.extension() {
    ///         Some(extension) => {
    ///             let extension = extension.to_str().unwrap_or_default();
    ///             SUPPORTED_FORMATS.contains(&extension)
    ///         }
    ///         None => file.is_dir,
    ///     };
    ///
    ///     if keep { Some(file) } else { None }
    /// }).unwrap();
    ///
    /// // My old terminal only display ASCII :(
    /// let mut ascii_file_explorer = FileExplorer::new().unwrap();
    /// ascii_file_explorer.set_filter_map(|mut file| {
    ///     file.name = file.name.chars()
    ///         .map(|c| if c.is_ascii() { c } else { '_' })
    ///         .collect();
    ///
    ///     Some(file)
    /// }).unwrap();
    /// ```
    pub fn set_filter_map(
        &mut self,
        f: impl Fn(File) -> Option<File> + Send + Sync + 'static,
    ) -> Result<()> {
        self.filter = Some(Arc::new(f));
        self.files = Self::get_files(
            &self.cwd,
            self.show_hidden,
            self.show_parent,
            self.filter.as_ref(),
            self.sort.as_ref(),
        )?;
        self.selected = 0;

        Ok(())
    }

    /// Removes the current filter and returns it if it exists.
    ///
    /// # Errors
    ///
    /// Will return `Err` if the current working directory can not be listed.
    ///
    /// # Examples
    /// ```no_run
    /// # use ratatui_explorer::FileExplorer;
    /// let mut file_explorer = FileExplorer::new().unwrap();
    /// file_explorer.set_filter_map(|file| if file.is_dir { Some(file) } else { None }).unwrap();
    ///
    ///  /* Only directories are shown */
    ///
    /// let filter = file_explorer.remove_filter_map().unwrap();
    ///
    /// /* All files and directories are shown again */
    /// ```
    pub fn remove_filter_map(&mut self) -> Result<Option<Arc<Filter>>> {
        let filter = self.filter.take();

        self.files = Self::get_files(
            &self.cwd,
            self.show_hidden,
            self.show_parent,
            None,
            self.sort.as_ref(),
        )?;
        self.selected = 0;

        Ok(filter)
    }

    /// Sets the order of the files in the `FileExplorer`.
    ///
    /// Directories are still listed before files, and the parent directory `../` stays first;
    /// `compare` only orders entries within those groups. If not set, entries are sorted by name.
    ///
    /// # Errors
    ///
    /// Will return `Err` if the current working directory can not be listed.
    ///
    /// # Examples
    /// ```no_run
    /// # use ratatui_explorer::FileExplorer;
    /// let mut file_explorer = FileExplorer::new().unwrap();
    /// file_explorer
    ///     .set_sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    ///     .unwrap();
    /// ```
    pub fn set_sort_by(
        &mut self,
        compare: impl Fn(&File, &File) -> Ordering + Send + Sync + 'static,
    ) -> Result<()> {
        self.sort = Some(Arc::new(compare));
        self.files = Self::get_files(
            &self.cwd,
            self.show_hidden,
            self.show_parent,
            self.filter.as_ref(),
            self.sort.as_ref(),
        )?;
        self.selected = 0;

        Ok(())
    }

    /// Sets the theme of the file explorer.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// # use ratatui_explorer::{FileExplorer, Theme};
    /// let mut file_explorer = FileExplorer::new().unwrap();
    ///
    /// file_explorer.set_theme(Theme::default().add_default_title());
    /// ```
    #[inline]
    pub fn set_theme(&mut self, theme: Theme) {
        self.theme = theme;
    }

    /// Sets the selected file or directory index inside the current [`Vec`](https://doc.rust-lang.org/stable/std/vec/struct.Vec.html)
    /// of files and directories in the file explorer.
    ///
    /// If `show_parent` is set (is `true` by default), the file explorer add the parent directory at the beginning of the
    /// [`Vec`](https://doc.rust-lang.org/stable/std/vec/struct.Vec.html) of files, so setting the selected index to 0
    /// will select the parent directory (if the current working directory not the root directory).
    ///
    /// # Panics
    ///
    /// Panics if `selected` is greater or equal to the number of files (plus the parent directory if it exist) in the
    /// current working directory.
    ///
    /// # Examples
    ///
    /// Suppose you have this tree file, with `passport.png` selected inside `file_explorer`:
    /// ```plaintext
    /// /
    /// ├── .git
    /// └── Documents
    ///     ├── passport.png  <- selected (index 1)
    ///     └── resume.pdf
    /// ```
    /// You can set the selected index like this:
    /// ```no_run
    /// # use ratatui_explorer::FileExplorer;
    /// let mut file_explorer = FileExplorer::new().unwrap();
    ///
    /// /* user select `password.png` */
    ///
    /// // Because the file explorer add the parent directory at the beginning
    /// // of the `Vec` of files, index 0 is indeed the parent directory.
    /// file_explorer.set_selected_idx(0);
    /// assert_eq!(file_explorer.current().unwrap().path.display().to_string(), "/");
    ///
    /// file_explorer.set_selected_idx(1);
    /// assert_eq!(file_explorer.current().unwrap().path.display().to_string(), "/Documents/passport.png");
    ///
    /// #[test]
    /// #[should_panic]
    /// fn index_out_of_bound() {
    ///    let mut file_explorer = FileExplorer::new().unwrap();
    ///    file_explorer.set_selected_idx(3);
    /// }
    /// ```
    #[inline]
    pub fn set_selected_idx(&mut self, selected: usize) {
        assert!(selected < self.files.len());
        self.selected = selected;
    }

    /// Returns the current file or directory selected.
    ///
    /// Returns `None` if there is no file to select, which can happen when the parent directory is hidden
    /// (see [`set_show_parent`](Self::set_show_parent)) or when a filter removes every entry.
    ///
    /// # Examples
    ///
    /// Suppose you have this tree file, with `passport.png` selected inside `file_explorer`:
    /// ```plaintext
    /// /
    /// ├── .git
    /// └── Documents
    ///     ├── passport.png  <- selected
    ///     └── resume.pdf
    /// ```
    /// You can get the current file like this:
    /// ```no_run
    /// # use ratatui_explorer::FileExplorer;
    /// let file_explorer = FileExplorer::new().unwrap();
    ///
    /// /* user select `password.png` */
    ///
    /// let file = file_explorer.current().unwrap();
    /// assert_eq!(file.name, "passport.png");
    /// ```
    #[inline]
    #[must_use]
    pub fn current(&self) -> Option<&File> {
        if self.files.is_empty() {
            None
        } else {
            let file = self
                .files
                .get(self.selected)
                .expect("self.selected should always be a valid index");
            Some(file)
        }
    }

    /// Returns the current working directory of the file explorer.
    ///
    /// # Examples
    ///
    /// Suppose you have this tree file, with `passport.png` selected inside `file_explorer`:
    /// ```plaintext
    /// /
    /// ├── .git
    /// └── Documents
    ///     ├── passport.png  <- selected
    ///     └── resume.pdf
    /// ```
    /// You can get the current working directory like this:
    /// ```no_run
    /// # use ratatui_explorer::FileExplorer;
    /// let file_explorer = FileExplorer::new().unwrap();
    ///
    /// /* user select `password.png` */
    ///
    /// let cwd = file_explorer.cwd();
    /// assert_eq!(cwd.display().to_string(), "/Documents");
    /// ```
    #[inline]
    #[must_use]
    pub const fn cwd(&self) -> &PathBuf {
        &self.cwd
    }

    /// Indicates whether hidden files are currently visible in the file explorer.
    ///
    /// # Examples
    ///
    /// You can get the current value like this:
    /// ```no_run
    /// # use ratatui_explorer::FileExplorer;
    /// let mut file_explorer = FileExplorer::new().unwrap();
    ///
    /// // By default, hidden files are not shown.
    /// assert_eq!(file_explorer.show_hidden(), false);
    ///
    /// file_explorer.set_show_hidden(true);
    /// assert_eq!(file_explorer.show_hidden(), true);
    /// ```
    #[inline]
    #[must_use]
    pub const fn show_hidden(&self) -> bool {
        self.show_hidden
    }

    /// Indicates whether parent directory is currently visible in the file explorer.
    ///
    /// # Examples
    ///
    /// You can get the current value like this:
    /// ```no_run
    /// # use ratatui_explorer::FileExplorer;
    /// let mut file_explorer = FileExplorer::new().unwrap();
    ///
    /// // By default, parent directory is shown.
    /// assert_eq!(file_explorer.show_parent(), true);
    ///
    /// file_explorer.set_show_parent(false);
    /// assert_eq!(file_explorer.show_parent(), false);
    /// ```
    #[inline]
    #[must_use]
    pub const fn show_parent(&self) -> bool {
        self.show_parent
    }

    /// Returns the a [`Vec`](https://doc.rust-lang.org/stable/std/vec/struct.Vec.html) of files and directories in the
    /// current working directory of the file explorer, plus the parent directory if it exist and `show_parent` is set.
    ///
    /// # Examples
    ///
    /// Suppose you have this tree file, with `passport.png` selected inside `file_explorer`:
    /// ```plaintext
    /// /
    /// ├── .git
    /// └── Documents
    ///     ├── passport.png  <- selected
    ///     └── resume.pdf
    /// ```
    /// You can get the [`Vec`](https://doc.rust-lang.org/stable/std/vec/struct.Vec.html) of files and directories like this:
    /// ```no_run
    /// # use ratatui_explorer::FileExplorer;
    /// let file_explorer = FileExplorer::new().unwrap();
    ///
    /// /* user select `password.png` */
    ///
    /// let files = file_explorer.files();
    /// assert_eq!(files.len(), 3); // 2 files and 1 parent directory
    /// ```
    #[inline]
    #[must_use]
    pub const fn files(&self) -> &Vec<File> {
        &self.files
    }

    /// Returns the index of the selected file or directory in the current [`Vec`](https://doc.rust-lang.org/stable/std/vec/struct.Vec.html)
    /// of files and directories in the current working directory of the file explorer.
    /// Note that if no files are currently shown, the returned value is `0` but it doesn't refer to any file:
    /// use [`current`](Self::current) to know if a file is actually selected.
    ///
    /// # Examples
    ///
    /// Suppose you have this tree file, with `passport.png` selected inside `file_explorer`:
    /// ```plaintext
    /// /
    /// ├── .git
    /// └── Documents
    ///     ├── passport.png  <- selected (index 1)
    ///     └── resume.pdf
    /// ```
    /// You can get the selected index like this:
    /// ```no_run
    /// # use ratatui_explorer::FileExplorer;
    /// let file_explorer = FileExplorer::new().unwrap();
    ///
    /// /* user select `password.png` */
    ///
    /// let selected_idx = file_explorer.selected_idx();
    ///
    /// // Because, by default, the file explorer add the parent directory at the beginning
    /// // of the `Vec` of files, the selected index will be 1.
    /// assert_eq!(selected_idx, 1);
    /// ```
    #[inline]
    #[must_use]
    pub const fn selected_idx(&self) -> usize {
        self.selected
    }

    /// Returns the theme of the file explorer.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// # use ratatui_explorer::{FileExplorer, Theme};
    /// let file_explorer = FileExplorer::new().unwrap();
    ///
    /// assert_eq!(file_explorer.theme(), &Theme::new());
    /// ```
    #[inline]
    #[must_use]
    pub const fn theme(&self) -> &Theme {
        &self.theme
    }

    #[allow(missing_docs)]
    #[inline]
    #[deprecated(
        since = "0.3.0",
        note = "Use `FileExplorerBuilder::build_with_theme` instead"
    )]
    pub fn with_theme(theme: Theme) -> Result<FileExplorer> {
        FileExplorerBuilder::build_with_theme(theme)
    }

    /// Get the files and directories in the current working directory.
    /// If `show_parent` is set to `true`, add the parent directory at the beginning of the [`Vec`](https://doc.rust-lang.org/stable/std/vec/struct.Vec.html)
    /// of files if it exist.
    fn get_files(
        working_dir: &Path,
        show_hidden: bool,
        show_parent: bool,
        filter: Option<&Arc<Filter>>,
        sort: Option<&Arc<Sort>>,
    ) -> Result<Vec<File>> {
        let (mut dirs, mut none_dirs): (Vec<_>, Vec<_>) = std::fs::read_dir(working_dir)?
            .filter_map(|entry| {
                let entry = entry.ok()?;
                let path = entry.path();
                let metadata = path.metadata().ok();
                let file_type = metadata.as_ref().map(|f| f.file_type());
                let is_dir = file_type.is_some_and(|f| f.is_dir());

                let name = entry.file_name().to_string_lossy().into_owned();
                let name = if is_dir { format!("{name}/") } else { name };

                let is_hidden = {
                    #[cfg(unix)]
                    {
                        name.starts_with('.')
                    }

                    #[cfg(windows)]
                    {
                        use std::os::windows::fs::MetadataExt;
                        const FILE_ATTRIBUTE_HIDDEN: u32 = 0x2;
                        metadata.is_some_and(|f| f.file_attributes() & FILE_ATTRIBUTE_HIDDEN != 0)
                    }
                };

                let file = File {
                    name,
                    path,
                    is_dir,
                    is_hidden,
                    file_type,
                };
                if !show_hidden && file.is_hidden {
                    None
                } else if let Some(filter) = &filter {
                    filter(file)
                } else {
                    Some(file)
                }
            })
            .partition(|file| file.is_dir);

        if let Some(sort) = sort {
            dirs.sort_unstable_by(|f1, f2| sort(f1, f2));
            none_dirs.sort_unstable_by(|f1, f2| sort(f1, f2));
        } else {
            dirs.sort_unstable_by(|f1, f2| f1.name.cmp(&f2.name));
            none_dirs.sort_unstable_by(|f1, f2| f1.name.cmp(&f2.name));
        }

        let files = if show_parent && let Some(parent) = working_dir.parent() {
            let mut files = Vec::with_capacity(1 + dirs.len() + none_dirs.len());

            let parent = File {
                name: "../".to_owned(),
                path: parent.to_path_buf(),
                is_dir: true,
                is_hidden: false,
                file_type: None,
            };
            if let Some(filter) = &filter {
                if let Some(parent) = filter(parent) {
                    files.push(parent);
                }
            } else {
                files.push(parent);
            }

            files.extend(dirs);
            files.extend(none_dirs);

            files
        } else {
            let mut files = Vec::with_capacity(dirs.len() + none_dirs.len());

            files.extend(dirs);
            files.extend(none_dirs);

            files
        };

        Ok(files)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::fs::{self, File};
    use tempfile::TempDir;

    /// Build this temporary file system:
    /// ```plaintext
    /// <unknow>
    /// └ root
    ///   ├── .git
    ///   └── Documents
    ///       ├── passport.png
    ///       └── resume.pdf
    /// ```
    fn build_tmp_file_system() -> Result<TempDir> {
        let root = TempDir::new()?;

        let git_path = root.path().join(".git");
        let documents_path = root.path().join("Documents");
        let passport_path = root.path().join("Documents/passport.png");
        let resume_path = root.path().join("Documents/resume.pdf");

        fs::create_dir(git_path)?;
        fs::create_dir(documents_path)?;
        File::create(passport_path)?;
        File::create(resume_path)?;

        Ok(root)
    }

    #[test]
    fn test_thread_safe() {
        fn is_sync<T: Sync>() {}

        fn is_send<T: Send>() {}

        is_send::<FileExplorer>();
        is_sync::<FileExplorer>();
    }

    #[test]
    fn test_set_cwd_does_not_change_displayed_path_on_failure() -> Result<()> {
        let tmp_dir = TempDir::new()?;
        let does_not_exist_path = tmp_dir.path().join("does_not_exist");
        assert!(!does_not_exist_path.exists());

        let mut explorer = FileExplorer::new()?;
        let previous_cwd = explorer.cwd().clone();

        let result = explorer.set_cwd(does_not_exist_path);
        assert!(result.is_err());
        assert_eq!(&previous_cwd, explorer.cwd());

        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn test_hidden_files_are_ignored() -> Result<()> {
        let root = build_tmp_file_system()?;

        let mut explorer = FileExplorerBuilder::build_with_working_dir(root.path())?;
        assert_eq!(explorer.files().len(), 2);

        explorer.set_show_hidden(true)?;
        assert_eq!(explorer.files().len(), 3);

        Ok(())
    }

    /// Build an explorer whose filter removes every entry, so that `files` is empty.
    fn build_empty_explorer() -> Result<(TempDir, FileExplorer)> {
        let root = build_tmp_file_system()?;
        let documents_path = root.path().join("Documents");

        let mut explorer = FileExplorerBuilder::build_with_working_dir(documents_path)?;
        explorer.set_filter_map(|_| None)?;

        assert!(explorer.files().is_empty());

        Ok((root, explorer))
    }

    #[test]
    fn test_empty_files_has_no_current() -> Result<()> {
        let (_root, explorer) = build_empty_explorer()?;

        assert!(explorer.current().is_none());
        assert_eq!(explorer.selected_idx(), 0);

        Ok(())
    }

    #[test]
    fn test_empty_files_handle_does_not_panic() -> Result<()> {
        let (_root, mut explorer) = build_empty_explorer()?;

        for input in [
            Input::Up,
            Input::Down,
            Input::Home,
            Input::End,
            Input::PageUp,
            Input::PageDown,
            Input::Right,
            Input::ToggleShowHidden,
            Input::None,
        ] {
            explorer.handle(input)?;

            assert_eq!(explorer.selected_idx(), 0);
            assert!(explorer.current().is_none());
        }

        Ok(())
    }

    #[test]
    fn test_empty_files_left_goes_to_parent() -> Result<()> {
        let (root, mut explorer) = build_empty_explorer()?;

        explorer.handle(Input::Left)?;

        assert_eq!(explorer.cwd(), root.path());
        assert!(explorer.files().is_empty());
        assert!(explorer.current().is_none());

        Ok(())
    }

    #[test]
    fn test_empty_files_render_does_not_panic() -> Result<()> {
        use ratatui::{buffer::Buffer, layout::Rect, widgets::WidgetRef};

        let (_root, explorer) = build_empty_explorer()?;

        let area = Rect::new(0, 0, 20, 5);
        let mut buf = Buffer::empty(area);
        explorer.widget().render_ref(area, &mut buf);

        Ok(())
    }

    #[test]
    fn test_remove_filter_restores_current() -> Result<()> {
        let (_root, mut explorer) = build_empty_explorer()?;

        explorer.remove_filter_map()?;

        assert_eq!(explorer.files().len(), 3);
        assert_eq!(explorer.selected_idx(), 0);
        assert_eq!(explorer.current().unwrap().name, "../");

        Ok(())
    }

    #[test]
    fn test_parent_are_hidden_if_asked() -> Result<()> {
        let root = build_tmp_file_system()?;
        let documents_path = root.path().join("Documents");

        let mut explorer = FileExplorerBuilder::build_with_working_dir(documents_path)?;

        assert_eq!(explorer.files().len(), 3);
        assert!(explorer.files().iter().any(|file| file.name == "../"));

        explorer.set_show_parent(false)?;

        assert_eq!(explorer.files().len(), 2);
        assert!(explorer.files().iter().all(|file| file.name != "../"));

        Ok(())
    }

    #[test]
    fn test_toggle_show_parent_input() -> Result<()> {
        let root = build_tmp_file_system()?;
        let documents_path = root.path().join("Documents");

        let mut explorer = FileExplorerBuilder::build_with_working_dir(documents_path)?;
        assert!(explorer.show_parent());

        explorer.handle(Input::ToggleShowParent)?;
        assert!(!explorer.show_parent());
        assert!(explorer.files().iter().all(|file| file.name != "../"));

        explorer.handle(Input::ToggleShowParent)?;
        assert!(explorer.show_parent());
        assert!(explorer.files().iter().any(|file| file.name == "../"));

        Ok(())
    }

    #[test]
    fn test_builder_show_parent_false() -> Result<()> {
        let root = build_tmp_file_system()?;
        let documents_path = root.path().join("Documents");

        let explorer = FileExplorerBuilder::default()
            .working_dir(documents_path)
            .show_parent(false)
            .build()?;

        assert!(!explorer.show_parent());
        assert_eq!(explorer.files().len(), 2);

        Ok(())
    }

    #[test]
    fn test_empty_directory_without_parent() -> Result<()> {
        let root = TempDir::new()?;

        let mut explorer = FileExplorerBuilder::default()
            .working_dir(root.path())
            .show_parent(false)
            .build()?;

        assert!(explorer.files().is_empty());
        assert!(explorer.current().is_none());

        for input in [
            Input::Up,
            Input::Down,
            Input::Home,
            Input::End,
            Input::PageUp,
            Input::PageDown,
            Input::Right,
        ] {
            explorer.handle(input)?;

            assert_eq!(explorer.selected_idx(), 0);
            assert!(explorer.current().is_none());
        }

        // Showing the parent again makes `../` the only (and selected) entry.
        explorer.handle(Input::ToggleShowParent)?;
        assert_eq!(explorer.files().len(), 1);
        assert_eq!(explorer.current().unwrap().name, "../");

        explorer.handle(Input::ToggleShowParent)?;
        assert!(explorer.files().is_empty());
        assert!(explorer.current().is_none());

        Ok(())
    }

    #[test]
    fn test_apply_filter_hide_files() -> Result<()> {
        let root = build_tmp_file_system()?;
        let documents_path = root.path().join("Documents");

        let mut explorer = FileExplorerBuilder::build_with_working_dir(documents_path)?;
        assert_eq!(explorer.files().len(), 3);

        explorer
            .set_filter_map(|file| if file.is_dir { Some(file) } else { None })
            .unwrap();
        assert_eq!(explorer.files().len(), 1);

        Ok(())
    }

    #[test]
    fn test_removing_filter_show_files() -> Result<()> {
        let root = build_tmp_file_system()?;
        let documents_path = root.path().join("Documents");

        let mut explorer = FileExplorerBuilder::build_with_working_dir(documents_path)?;
        assert_eq!(explorer.files().len(), 3);

        explorer
            .set_filter_map(|file| if file.is_dir { Some(file) } else { None })
            .unwrap();
        assert_eq!(explorer.files().len(), 1);

        explorer.remove_filter_map()?;
        assert_eq!(explorer.files().len(), 3);

        Ok(())
    }

    #[test]
    fn test_filter_is_apply_when_changing_working_dir() -> Result<()> {
        let root = build_tmp_file_system()?;
        let documents_path = root.path().join("Documents");

        let mut explorer = FileExplorerBuilder::build_with_working_dir(documents_path)?;
        explorer
            .set_filter_map(|file| {
                let keep = !file.name.ends_with("png");
                if keep { Some(file) } else { None }
            })
            .unwrap();
        assert_eq!(explorer.files().len(), 2);

        // Exit and re-entre Documents/
        explorer.handle(Input::Left)?;
        explorer.handle(Input::Down)?;
        explorer.handle(Input::Right)?;

        assert_eq!(explorer.files().len(), 2);

        Ok(())
    }

    #[test]
    fn test_filter_mutate_files() -> Result<()> {
        let root = build_tmp_file_system()?;
        let documents_path = root.path().join("Documents");

        let mut explorer = FileExplorerBuilder::build_with_working_dir(documents_path)?;
        explorer
            .set_filter_map(|mut file| {
                let is_png = file.name.ends_with("png");
                if is_png {
                    file.name = file.name.replace("png", "jpg");
                }
                Some(file)
            })
            .unwrap();
        assert_eq!(explorer.files().len(), 3);

        let names = ["../", "passport.jpg", "resume.pdf"];

        for (file, name) in explorer.files().iter().zip(names.iter()) {
            assert_eq!(&file.name, name)
        }

        Ok(())
    }

    #[test]
    fn test_filter_operate_on_parent() -> Result<()> {
        let root = build_tmp_file_system()?;
        let documents_path = root.path().join("Documents");

        let mut explorer = FileExplorerBuilder::build_with_working_dir(documents_path)?;
        explorer
            .set_filter_map(|file| if file.is_dir { None } else { Some(file) })
            .unwrap();

        assert_eq!(explorer.files().len(), 2);

        explorer.remove_filter_map()?;
        assert_eq!(explorer.files().len(), 3);

        Ok(())
    }

    /// Build this temporary file system:
    /// ```plaintext
    /// <unknow>
    /// └ root
    ///   ├── a_dir
    ///   ├── B_dir
    ///   │   ├── x.txt
    ///   │   └── Y.txt
    ///   ├── a.txt
    ///   ├── B.txt
    ///   └── c.txt
    /// ```
    fn build_mixed_case_file_system() -> Result<TempDir> {
        let root = TempDir::new()?;

        let a_dir_path = root.path().join("a_dir");
        let b_dir_path = root.path().join("B_dir");
        let x_path = root.path().join("B_dir/x.txt");
        let y_path = root.path().join("B_dir/Y.txt");
        let a_path = root.path().join("a.txt");
        let b_path = root.path().join("B.txt");
        let c_path = root.path().join("c.txt");

        fs::create_dir(a_dir_path)?;
        fs::create_dir(b_dir_path)?;
        File::create(x_path)?;
        File::create(y_path)?;
        File::create(a_path)?;
        File::create(b_path)?;
        File::create(c_path)?;

        Ok(root)
    }

    #[test]
    fn test_sort_by_orders_within_dirs_and_files() -> Result<()> {
        let root = build_mixed_case_file_system()?;

        let mut explorer = FileExplorerBuilder::build_with_working_dir(root.path())?;
        let names: Vec<_> = explorer.files().iter().map(|f| f.name.as_str()).collect();
        assert_eq!(
            names,
            ["../", "B_dir/", "a_dir/", "B.txt", "a.txt", "c.txt"]
        );

        explorer.set_sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()))?;
        let names: Vec<_> = explorer.files().iter().map(|f| f.name.as_str()).collect();
        assert_eq!(
            names,
            ["../", "a_dir/", "B_dir/", "a.txt", "B.txt", "c.txt"]
        );

        Ok(())
    }

    #[test]
    fn test_sort_by_is_applied_when_changing_working_dir() -> Result<()> {
        let root = build_mixed_case_file_system()?;

        let mut explorer = FileExplorerBuilder::default()
            .working_dir(root.path())
            .show_parent(false)
            .sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            .build()?;
        explorer.set_cwd(root.path().join("B_dir"))?;

        let names: Vec<_> = explorer.files().iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["x.txt", "Y.txt"]);

        Ok(())
    }
}
