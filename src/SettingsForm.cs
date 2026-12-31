using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Threading.Tasks;
using System.Windows.Forms;

namespace MouseBatteryTray
{
    // What the settings window needs from the running app (implemented by TrayContext).
    interface IAppHost
    {
        List<DeviceTrack> Tracks { get; }
        string SelectedKey { get; }
        DateTime LastRefresh { get; }    // DateTime.MinValue = no reading yet
        bool Busy { get; }
        Reading Current { get; }         // reading of the displayed mouse
        DeviceTrack CurrentTrack { get; }
        void SelectDevice(string key);
        void SetLanguage(string code);
        void SetTheme(string mode);
        void SetVisualStyle(string style);
        void SetEffects(bool on);
        bool SetStartup(bool on, out string error);
        void SetAlert(bool enabled, int level);
        void SetInterval(int seconds);
        void SetAdaptive(bool on);
        void SetIconPercent(bool on);
        void SetColorLevels(int green, int yellow);
        void SetLogging(bool on);
        DateTime NextRefresh { get; }
        void RefreshNow();
        void Exit();
        event EventHandler StateChanged;
    }

    enum UpdateState { Idle, Checking, UpToDate, Available, Downloading, Error }

    // ------------------------------------------------------------------
    //  Settings window: a normal window with its own taskbar button.
    //  Closing it does not stop the app.
    // ------------------------------------------------------------------
    class SettingsForm : Form
    {
        public const string GitHubUrl = "https://github.com/" + Updater.Repo;

        readonly IAppHost host;
        readonly float s;
        bool loading, savingColors;

        // Three pages ("General", "Styles", "About") under a tab strip, version and Close button below them.
        const int ContentWidth = 666, Gap = 12;
        readonly TabStrip tabs = new TabStrip();
        readonly Panel pages = new Panel();                 // scrolls when the screen is too small
        readonly Panel table = new Panel(), styles = new Panel(), about = new Panel();
        bool ready;                                         // everything is created: the layout can be computed

        // General page
        readonly StatusCard status = new StatusCard();
        readonly Card gGeneral = new Card(), gReading = new Card(), gBattery = new Card(), gDiag = new Card();
        readonly Label lLanguage = new Label(), lAlert = new Label(), lGreen = new Label(), lYellow = new Label(), lColorHint = new Label();
        readonly Label lMouse = new Label(), lMouseHint = new Label(), lInterval = new Label(), lLogHint = new Label();
        readonly StyledCombo cLanguage = new StyledCombo(), cMouse = new StyledCombo(), cInterval = new StyledCombo();
        readonly Toggle xStartup = new Toggle(), xAlert = new Toggle(), xIconPercent = new Toggle(), xAdaptive = new Toggle(), xLog = new Toggle();
        readonly NumberBox nAlert = new NumberBox(), nGreen = new NumberBox(), nYellow = new NumberBox();
        readonly List<Label> percents = new List<Label>();
        readonly Button bRefresh = new StyledButton();
        readonly LinkLabel kLogFolder = new LinkLabel();
        readonly List<string> mouseKeys = new List<string>();

        // Styles page
        readonly Card gStyle = new Card();
        readonly Label lTheme = new Label(), lEffectsHint = new Label();
        readonly StyledCombo cTheme = new StyledCombo();
        readonly Toggle xEffects = new Toggle();
        readonly List<StyleCard> cards = new List<StyleCard>();

        // About page
        readonly Card gUpdates = new Card(), gAbout = new Card(), gCharge = new Card();
        readonly Label lCurrent = new Label(), lUpdate = new Label(), lVersion = new Label(), lLicense = new Label();
        readonly Label lChargeText = new Label(), lUnofficial = new Label();
        readonly Button bCheck = new StyledButton(), bInstall = new StyledButton();
        readonly LinkLabel kNotes = new LinkLabel(), kGitHub = new LinkLabel(), kLicense = new LinkLabel();

        // Footer
        readonly LinkLabel kFooter = new LinkLabel();
        readonly Button bClose = new StyledButton();
        UpdateState updState = UpdateState.Idle;
        UpdateInfo update;
        string updError = "";
        int updPercent;

        public SettingsForm(IAppHost appHost)
        {
            host = appHost;
            using (Graphics g = Graphics.FromHwnd(IntPtr.Zero)) s = g.DpiX / 96f;

            FormBorderStyle = FormBorderStyle.FixedSingle;
            MaximizeBox = false;
            MinimizeBox = true;
            ShowInTaskbar = true;
            StartPosition = FormStartPosition.CenterScreen;
            AutoScaleMode = AutoScaleMode.None;
            try { Icon = Icon.ExtractAssociatedIcon(Application.ExecutablePath); } catch { }

            foreach (StyledCombo c in new StyledCombo[] { cLanguage, cMouse, cInterval, cTheme })
            {
                StyledCombo combo = c;
                combo.ItemHeight = S(22);
                combo.HandleCreated += delegate { Theme.ApplyNative(combo, true); };
                combo.MouseWheel += KeepValueOnWheel;
            }
            cLanguage.Width = S(130);
            cMouse.Width = S(168);
            cInterval.Width = S(96);
            cTheme.Width = S(168);
            foreach (NumberBox n in new NumberBox[] { nAlert, nGreen, nYellow })
            {
                n.Minimum = 0;
                n.Maximum = 100;
                n.Increment = 5;
                n.Width = S(62);
                n.MouseWheel += KeepValueOnWheel;
            }
            nAlert.Minimum = AppSettings.AlertMin;
            nAlert.Maximum = AppSettings.AlertMax;
            foreach (Button b in new Button[] { bRefresh, bCheck, bInstall, bClose })
            {
                b.AutoSize = true;
                b.AutoSizeMode = AutoSizeMode.GrowAndShrink;
                b.Padding = new Padding(S(10), S(2), S(10), S(2));
            }
            foreach (Label l in new Label[] { lColorHint, lMouseHint, lLogHint, lEffectsHint, lChargeText, lUnofficial, lVersion, lLicense, lUpdate })
                l.Tag = "hint";

            // General
            status.Action = bRefresh;
            status.Controls.Add(bRefresh);
            gGeneral.Add(lLanguage, cLanguage).Add(xStartup, null);
            gReading.Add(lMouse, cMouse).Add(lMouseHint, null).Add(lInterval, cInterval).Add(xAdaptive, null);
            gBattery.Add(xAlert, null).Add(lAlert, Percent(nAlert)).Add(xIconPercent, null)
                    .Add(lGreen, Percent(nGreen)).Add(lYellow, Percent(nYellow)).Add(lColorHint, null);
            gDiag.Add(xLog, null).Add(lLogHint, null).Add(kLogFolder, null);
            table.Controls.AddRange(new Control[] { status, gGeneral, gReading, gBattery, gDiag });

            // Styles: light/dark theme, transparency effects, one card per style
            gStyle.Add(lTheme, cTheme).Add(xEffects, null).Add(lEffectsHint, null);
            styles.Controls.Add(gStyle);
            foreach (string key in Theme.Styles)
            {
                StyleCard card = new StyleCard(key);
                card.Picked += delegate(object sender, EventArgs e) { host.SetVisualStyle(((StyleCard)sender).Key); };
                cards.Add(card);
                styles.Controls.Add(card);
            }

            // About
            gUpdates.Add(lCurrent, null).Add(lUpdate, null).Add(bCheck, bInstall).Add(kNotes, null);
            gAbout.Add(lVersion, null).Add(kGitHub, null).Add(lLicense, kLicense).Add(lUnofficial, null);
            gCharge.Add(lChargeText, null);
            about.Controls.AddRange(new Control[] { gUpdates, gAbout, gCharge });

            styles.Visible = false;
            about.Visible = false;
            pages.AutoScroll = true;
            pages.HandleCreated += delegate { Theme.ApplyNative(pages, false); };
            pages.Controls.AddRange(new Control[] { table, styles, about });
            kFooter.UseMnemonic = false;
            Controls.AddRange(new Control[] { tabs, pages, kFooter, bClose });
            CancelButton = bClose;
            // Events
            tabs.SelectedChanged += delegate { ShowPage(tabs.Selected); };
            xEffects.CheckedChanged += delegate { if (!loading) host.SetEffects(xEffects.Checked); };
            cLanguage.SelectedIndexChanged += delegate { if (!loading) host.SetLanguage(cLanguage.SelectedIndex == 0 ? "fr" : "en"); };
            cTheme.SelectedIndexChanged += delegate { if (!loading && cTheme.SelectedIndex >= 0) host.SetTheme(Theme.Modes[cTheme.SelectedIndex]); };
            xStartup.CheckedChanged += delegate
            {
                if (loading) return;
                string error;
                if (!host.SetStartup(xStartup.Checked, out error))
                    MessageBox.Show(this, Lang.F("Err.Startup", error), Lang.T("App.Name"), MessageBoxButtons.OK, MessageBoxIcon.Warning);
            };
            xAlert.CheckedChanged += delegate { EnableAlert(); if (!loading) host.SetAlert(xAlert.Checked, (int)nAlert.Value); };
            nAlert.ValueChanged += delegate { if (!loading) host.SetAlert(xAlert.Checked, (int)nAlert.Value); };
            xIconPercent.CheckedChanged += delegate { if (!loading) host.SetIconPercent(xIconPercent.Checked); };
            nGreen.ValueChanged += delegate { SaveColors(); };
            nYellow.ValueChanged += delegate { SaveColors(); };
            cMouse.SelectedIndexChanged += delegate
            {
                if (loading || cMouse.SelectedIndex < 0) return;
                host.SelectDevice(cMouse.SelectedIndex == 0 ? "" : mouseKeys[cMouse.SelectedIndex - 1]);
            };
            cInterval.SelectedIndexChanged += delegate { if (!loading && cInterval.SelectedIndex >= 0) host.SetInterval(AppSettings.Intervals[cInterval.SelectedIndex]); };
            bRefresh.Click += delegate { host.RefreshNow(); UpdateStatus(); };
            xAdaptive.CheckedChanged += delegate { if (!loading) host.SetAdaptive(xAdaptive.Checked); };
            xLog.CheckedChanged += delegate { if (!loading) host.SetLogging(xLog.Checked); };
            kLogFolder.LinkClicked += delegate { OpenFolder(Logger.Folder); };
            bClose.Click += delegate { Close(); };
            bCheck.Click += delegate { CheckForUpdate(); };
            kFooter.LinkClicked += delegate
            {
                tabs.Selected = 2;
                if (updState == UpdateState.Idle || updState == UpdateState.UpToDate || updState == UpdateState.Error) CheckForUpdate();
            };
            bInstall.Click += delegate { InstallUpdate(); };
            kNotes.LinkClicked += delegate { if (update != null && update.PageUrl.Length > 0) Open(update.PageUrl); };
            kGitHub.LinkClicked += delegate { Open(GitHubUrl); };
            kLicense.LinkClicked += delegate
            {
                string local = Path.Combine(Path.GetDirectoryName(Application.ExecutablePath), "LICENSE.txt");
                Open(File.Exists(local) ? local : GitHubUrl + "/blob/main/LICENSE");
            };

            host.StateChanged += OnHostChanged;
            Lang.Changed += OnLangChanged;
            Theme.Changed += OnThemeChanged;

            ApplyTexts();
            LoadValues();
            ready = true;
            ApplyTheme();
        }

        int S(int px) { return (int)Math.Round(px * s); }

        // ---- Layout ----

        // Number box followed by "%".
        Panel Percent(NumberBox n)
        {
            Panel box = new Panel();
            Label l = new Label();
            l.TextAlign = ContentAlignment.MiddleLeft;
            box.Size = new Size(n.Width + S(20), n.Height);
            l.SetBounds(n.Width + S(3), 0, S(17), n.Height);
            box.Controls.Add(n);
            box.Controls.Add(l);
            percents.Add(l);
            return box;
        }

        // Stacks cards from the given position, then stretches the last one of the shorter column.
        int Columns(int top, Card[] left, Card[] right)
        {
            int w = (S(ContentWidth) - S(Gap)) / 2, end = 0;
            int[] bottom = new int[2];
            Card[][] cols = { left, right };
            for (int c = 0; c < 2; c++)
            {
                int y = top;
                foreach (Card card in cols[c])
                {
                    int h = card.Arrange(w, s);
                    card.SetBounds(c * (w + S(Gap)), y, w, h);
                    y += h + S(Gap);
                }
                bottom[c] = y - S(Gap);
                end = Math.Max(end, bottom[c]);
            }
            for (int c = 0; c < 2; c++) cols[c][cols[c].Length - 1].Height += end - bottom[c];
            return end;
        }

        // Places everything. All pages share one height (the largest), so the window does not jump when switching
        // tabs; it is limited to the screen, and the pages then scroll.
        void Arrange()
        {
            if (!ready) return;
            SuspendLayout();
            int w = S(ContentWidth), gap = S(Gap);
            pages.AutoScrollPosition = Point.Empty;
            // The height of a number box follows the font of the style.
            foreach (Label l in percents) l.Parent.Height = l.Height = l.Parent.Controls[0].Height;

            Size rb = bRefresh.GetPreferredSize(Size.Empty);
            status.SetBounds(0, 0, w, S(92));
            bRefresh.SetBounds(w - S(18) - rb.Width, (status.Height - rb.Height) / 2, rb.Width, rb.Height);
            int general = Columns(status.Height + gap, new Card[] { gGeneral, gReading }, new Card[] { gBattery, gDiag });

            int top = gStyle.Arrange(w, s), cw = (w - 2 * gap) / 3, ch = S(196);
            gStyle.SetBounds(0, 0, w, top);
            for (int i = 0; i < cards.Count; i++)
                cards[i].SetBounds(i % 3 * (cw + gap), top + gap + i / 3 * (ch + gap), cw, ch);
            int look = top + (cards.Count + 2) / 3 * (ch + gap);

            int info = Columns(0, new Card[] { gUpdates, gAbout }, new Card[] { gCharge });
            table.SetBounds(0, 0, w, general);
            styles.SetBounds(0, 0, w, look);
            about.SetBounds(0, 0, w, info);

            int pad = S(18), y = S(8);
            tabs.Location = new Point(pad, y);
            tabs.Width = w;
            y = tabs.Bottom + S(14);
            Size cb = bClose.GetPreferredSize(Size.Empty);
            int bottom = S(14) + cb.Height + S(14);
            int all = Math.Max(general, Math.Max(look, info));
            int max = Math.Max(S(200), WorkArea.Height - SizeFromClientSize(Size.Empty).Height - y - bottom);
            bool scroll = all > max;
            pages.SetBounds(pad, y, w + (scroll ? SystemInformation.VerticalScrollBarWidth + S(4) : 0), Math.Min(all, max));
            y = pages.Bottom + S(14);
            bClose.SetBounds(pad + w - cb.Width, y, cb.Width, cb.Height);
            Size fs = Draw.Text(kFooter.Text, kFooter.Font, w - cb.Width - gap);
            kFooter.SetBounds(pad - S(3), y + (cb.Height - fs.Height) / 2, fs.Width + S(8), fs.Height + 1);
            Size client = new Size(pages.Right + (scroll ? S(8) : pad), y + cb.Height + S(14));
            if (ClientSize != client) ClientSize = client;
            ResumeLayout(true);
        }
        Rectangle WorkArea
        {
            get { return (Visible ? Screen.FromControl(this) : Screen.FromPoint(Cursor.Position)).WorkingArea; }
        }

        // A style with larger fonts makes the window taller: move it up rather than under the taskbar.
        protected override void OnSizeChanged(EventArgs e)
        {
            base.OnSizeChanged(e);
            if (!Visible || WindowState != FormWindowState.Normal) return;
            Rectangle wa = WorkArea;
            if (Bottom > wa.Bottom && Top > wa.Top) Top = Math.Max(wa.Top, wa.Bottom - Height);
        }

        void ShowPage(int index)
        {
            pages.AutoScrollPosition = Point.Empty;
            table.Visible = index == 0;
            styles.Visible = index == 1;
            about.Visible = index == 2;
        }

        // Scrolling a page must not change the setting that happens to be under the mouse.
        void KeepValueOnWheel(object sender, MouseEventArgs e)
        {
            ComboBox c = sender as ComboBox;
            HandledMouseEventArgs h = e as HandledMouseEventArgs;
            if (h != null && pages.VerticalScroll.Visible && (c == null || !c.DroppedDown)) h.Handled = true;
        }

        protected override bool ProcessCmdKey(ref Message msg, Keys keyData)
        {
            if (keyData == (Keys.Control | Keys.Tab) || keyData == (Keys.Control | Keys.Shift | Keys.Tab))
            {
                int step = (keyData & Keys.Shift) != 0 ? tabs.Count - 1 : 1;
                tabs.Selected = (tabs.Selected + step) % tabs.Count;
                return true;
            }
            return base.ProcessCmdKey(ref msg, keyData);
        }

        // ---- Texts (called again when the language changes) ----
        void ApplyTexts()
        {
            bool was = loading;
            loading = true;
            SuspendLayout();
            Text = Lang.T("Set.Title");
            gGeneral.Title.Text = Lang.T("Set.General");
            lLanguage.Text = Lang.T("Set.Language");
            xStartup.Text = Lang.T("Set.Startup");
            gReading.Title.Text = Lang.T("Set.ReadingTitle");
            lMouse.Text = Lang.T("Set.Mouse");
            lMouseHint.Text = Lang.T("Set.MouseHint");
            lInterval.Text = Lang.T("Set.Interval");
            xAdaptive.Text = Lang.T("Set.Adaptive");
            gBattery.Title.Text = Lang.T("Set.Battery");
            xAlert.Text = Lang.T("Set.Alert");
            lAlert.Text = Lang.T("Set.AlertLevel");
            xIconPercent.Text = Lang.T("Set.IconPercent");
            lGreen.Text = Lang.T("Set.ColorGreen");
            lYellow.Text = Lang.T("Set.ColorYellow");
            lColorHint.Text = Lang.T("Set.ColorHint");
            foreach (Label l in percents) l.Text = "%";
            bRefresh.Text = Lang.T("Menu.Refresh");
            gDiag.Title.Text = Lang.T("Set.Diagnostic");
            xLog.Text = Lang.T("Set.Log");
            kLogFolder.Text = Lang.T("Set.LogFolder");
            lLogHint.Text = Lang.F("Set.LogHint", Logger.Files, Logger.MaxBytes / (1024 * 1024));
            gUpdates.Title.Text = Lang.T("Set.Updates");
            lCurrent.Text = Lang.F("Upd.Current", Updater.Format(Updater.Current));
            bCheck.Text = Lang.T("Upd.Check");
            bInstall.Text = Lang.T("Upd.Install");
            kNotes.Text = Lang.T("Upd.Notes");
            gAbout.Title.Text = Lang.T("Set.About");
            lVersion.Text = Lang.T("App.Name") + " — " + Lang.F("About.Version", Updater.Format(Updater.Current));
            kGitHub.Text = Lang.T("About.GitHub");
            lLicense.Text = Lang.T("About.License");
            kLicense.Text = Lang.T("About.ViewLicense");
            gCharge.Title.Text = Lang.T("About.ChargeTitle");
            lChargeText.Text = Lang.T("About.ChargeText");
            lUnofficial.Text = Lang.T("About.Unofficial");
            bClose.Text = Lang.T("Set.Close");
            tabs.SetItems(new string[] { Lang.T("Set.TabGeneral"), Lang.T("Set.TabStyles"), Lang.T("Set.TabAbout") });
            gStyle.Title.Text = Lang.T("Set.Style");
            lTheme.Text = Lang.T("Set.Theme");
            xEffects.Text = Lang.T("Set.Effects");
            lEffectsHint.Text = Lang.T("Set.EffectsHint");
            // Names read by screen readers.
            cLanguage.AccessibleName = lLanguage.Text;
            cMouse.AccessibleName = lMouse.Text;
            cInterval.AccessibleName = lInterval.Text;
            cTheme.AccessibleName = lTheme.Text;
            nAlert.AccessibleName = lAlert.Text;
            nGreen.AccessibleName = lGreen.Text;
            nYellow.AccessibleName = lYellow.Text;
            ShowUpdateState();            foreach (StyleCard card in cards)
            {
                card.Title = Lang.T("Style." + card.Key);
                card.Description = Lang.T("Style." + card.Key + ".Desc");
                card.AccessibleName = card.Title;
                card.Invalidate();
            }

            Fill(cLanguage, new string[] { Lang.T("Lang.fr"), Lang.T("Lang.en") });
            List<string> themes = new List<string>();
            foreach (string m in Theme.Modes) themes.Add(Lang.T("Theme." + m));
            Fill(cTheme, themes.ToArray());
            List<string> intervals = new List<string>();
            foreach (int sec in AppSettings.Intervals)
                intervals.Add(sec < 60 ? Lang.F("Interval.Sec", sec) : Lang.F("Interval.Min", sec / 60));
            Fill(cInterval, intervals.ToArray());
            mouseKeys.Clear();      // the list also holds translated texts
            cMouse.Items.Clear();
            FillMice();
            UpdateStatus();
            ResumeLayout(true);
            Arrange();
            loading = was;
        }

        // Replaces the items of a combo box and keeps the selected position.
        static void Fill(ComboBox c, string[] items)
        {
            int sel = c.SelectedIndex;
            c.BeginUpdate();
            c.Items.Clear();
            c.Items.AddRange(items);
            if (sel >= 0 && sel < items.Length) c.SelectedIndex = sel;
            c.EndUpdate();
        }

        // Rebuilt only when a mouse appeared: an open list must not flicker after each reading.
        void FillMice()
        {
            List<string> keys = new List<string>();
            List<string> names = new List<string>();
            names.Add(Lang.T("Menu.Automatic"));
            foreach (DeviceTrack t in host.Tracks)
            {
                keys.Add(t.Key);
                names.Add(t.Name);
            }
            // Saved choice not seen since the app started: list it too, so the box shows the real setting.
            if (host.SelectedKey.Length > 0 && !keys.Contains(host.SelectedKey))
            {
                keys.Add(host.SelectedKey);
                names.Add(Lang.F("Menu.MouseAbsent", DeviceTrack.NameFromKey(host.SelectedKey)));
            }
            bool same = cMouse.Items.Count == names.Count;
            for (int i = 0; same && i < names.Count; i++) same = (string)cMouse.Items[i] == names[i] && (i == 0 || mouseKeys[i - 1] == keys[i - 1]);
            if (!same)
            {
                mouseKeys.Clear();
                mouseKeys.AddRange(keys);
                cMouse.BeginUpdate();
                cMouse.Items.Clear();
                cMouse.Items.AddRange(names.ToArray());
                cMouse.EndUpdate();
            }
            int index = mouseKeys.IndexOf(host.SelectedKey);
            cMouse.SelectedIndex = host.SelectedKey.Length == 0 || index < 0 ? 0 : index + 1;
            bool several = host.Tracks.Count > 1 || host.SelectedKey.Length > 0;
            if (cMouse.Enabled == several && ready) return;
            cMouse.Enabled = several;
            gReading.ShowRow(lMouseHint, !several);
            Arrange();
        }

        void EnableAlert()
        {
            nAlert.Enabled = xAlert.Checked;
            lAlert.ForeColor = xAlert.Checked ? Theme.Fg : Theme.Sub;
        }

        // Status card: displayed mouse, last and next reading.
        void UpdateStatus()
        {
            status.Current = host.Current;
            status.Track = host.CurrentTrack;
            if (host.Busy) status.Times = Lang.T("Set.Reading");
            else if (host.LastRefresh == DateTime.MinValue) status.Times = Lang.T("Set.NoReading");
            else if (host.NextRefresh > DateTime.Now)
                status.Times = Lang.F("Set.LastNext", host.LastRefresh.ToString("HH:mm:ss"), host.NextRefresh.ToString("HH:mm:ss"));
            else status.Times = Lang.F("Set.LastReading", host.LastRefresh.ToString("HH:mm:ss"));
            status.Invalidate();
        }
        // ---- Updates ----
        void ShowUpdateState()
        {
            switch (updState)
            {
                case UpdateState.Checking: lUpdate.Text = Lang.T("Upd.Checking"); break;
                case UpdateState.UpToDate: lUpdate.Text = Lang.T("Upd.UpToDate"); break;
                case UpdateState.Available: lUpdate.Text = Lang.F("Upd.Available", Updater.Format(update.Version)); break;
                case UpdateState.Downloading: lUpdate.Text = Lang.F("Upd.Downloading", Lang.Pct(updPercent)); break;
                case UpdateState.Error: lUpdate.Text = Lang.F("Upd.Error", updError); break;
                default: lUpdate.Text = ""; break;
            }
            bool available = updState == UpdateState.Available || updState == UpdateState.Downloading;
            bInstall.Visible = available;
            gUpdates.ShowRow(lUpdate, lUpdate.Text.Length > 0);
            gUpdates.ShowRow(kNotes, available && update != null && update.PageUrl.Length > 0);
            bInstall.Enabled = updState == UpdateState.Available;
            bCheck.Enabled = updState != UpdateState.Checking && updState != UpdateState.Downloading;
            string version = Lang.F("About.Version", Updater.Format(Updater.Current)) + "  ·  ";
            string link = updState == UpdateState.Idle || updState == UpdateState.Error ? Lang.T("Upd.Check") : lUpdate.Text;
            kFooter.Text = version + link;
            kFooter.LinkArea = new LinkArea(version.Length, link.Length);
            Arrange();
        }

        void SetUpdateState(UpdateState state)
        {
            if (IsDisposed) return;
            updState = state;
            ShowUpdateState();
        }

        void CheckForUpdate()
        {
            SetUpdateState(UpdateState.Checking);
            TaskScheduler uiThread = TaskScheduler.FromCurrentSynchronizationContext();
            Task.Factory.StartNew<UpdateInfo>(Updater.FetchLatest).ContinueWith(delegate(Task<UpdateInfo> t)
            {
                if (IsDisposed) return;
                if (t.IsFaulted)
                {
                    updError = t.Exception.GetBaseException().Message;
                    SetUpdateState(UpdateState.Error);
                    return;
                }
                update = t.Result;
                SetUpdateState(Updater.IsNewer(update) ? UpdateState.Available : UpdateState.UpToDate);
            }, uiThread);
        }

        void InstallUpdate()
        {
            if (update == null) return;
            if (MessageBox.Show(this, Lang.F("Upd.Confirm", Updater.Format(update.Version)), Lang.T("App.Name"),
                    MessageBoxButtons.YesNo, MessageBoxIcon.Question) != DialogResult.Yes) return;
            updPercent = 0;
            SetUpdateState(UpdateState.Downloading);
            UpdateInfo u = update;
            TaskScheduler uiThread = TaskScheduler.FromCurrentSynchronizationContext();
            Task.Factory.StartNew<string>(delegate
            {
                return Updater.Download(u, delegate(int pct)
                {
                    if (IsDisposed) return;
                    BeginInvoke(new MethodInvoker(delegate { updPercent = pct; ShowUpdateState(); }));
                });
            }).ContinueWith(delegate(Task<string> t)
            {
                if (IsDisposed) return;
                if (t.IsFaulted)
                {
                    updError = t.Exception.GetBaseException().Message;
                    SetUpdateState(UpdateState.Error);
                    return;
                }
                try
                {
                    // The installer closes the app anyway; quitting first avoids a "file in use" pause.
                    Updater.Launch(t.Result);
                    host.Exit();
                }
                catch (Exception ex)
                {
                    updError = ex.Message;
                    SetUpdateState(UpdateState.Error);
                }
            }, uiThread);
        }

        void SaveColors()
        {
            if (loading) return;
            savingColors = true;
            try { host.SetColorLevels((int)nGreen.Value, (int)nYellow.Value); }
            finally { savingColors = false; }
        }

        // A number is being typed: its text differs from the saved value.
        bool Typing(NumericUpDown n, int saved)
        {
            return !savingColors && ActiveControl == n && n.Text != saved.ToString();
        }

        // ---- Values (called again when something changes elsewhere, e.g. from the tray menu) ----
        void LoadValues()
        {
            bool was = loading;
            loading = true;
            cLanguage.SelectedIndex = Lang.Code == "fr" ? 0 : 1;
            cTheme.SelectedIndex = Array.IndexOf(Theme.Modes, Theme.Mode);
            xStartup.Checked = AppSettings.StartupEnabled();
            xAlert.Checked = AppSettings.AlertEnabled;
            nAlert.Value = AppSettings.AlertLevel;
            EnableAlert();
            xIconPercent.Checked = AppSettings.IconPercent;
            // A reading may finish while a level is being typed: touching the ranges would replace the typed text.
            if (!Typing(nGreen, AppSettings.GreenLevel) && !Typing(nYellow, AppSettings.YellowLevel))
            {
                // Ranges keep yellow below green; Value is set after the widest range so it is never clamped.
                nGreen.Minimum = 0; nGreen.Maximum = 100; nYellow.Minimum = 0; nYellow.Maximum = 100;
                nGreen.Value = AppSettings.GreenLevel;
                nYellow.Value = AppSettings.YellowLevel;
                nGreen.Minimum = nYellow.Value + AppSettings.ColorGap;
                nGreen.Maximum = AppSettings.GreenMax;
                nYellow.Minimum = AppSettings.YellowMin;
                nYellow.Maximum = nGreen.Value - AppSettings.ColorGap;
            }
            cInterval.SelectedIndex = Math.Max(0, Array.IndexOf(AppSettings.Intervals, AppSettings.IntervalSeconds));
            xAdaptive.Checked = AppSettings.Adaptive;
            xLog.Checked = AppSettings.LogEnabled;
            xEffects.Checked = Theme.Effects;
            foreach (StyleCard card in cards) card.Selected = card.Key == Theme.Style;
            FillMice();
            UpdateStatus();
            loading = was;
        }

        // ---- Theme and visual style ----
        void ApplyTheme()
        {
            Palette p = Theme.P;
            SuspendLayout();
            Font = Theme.SharedFont(p.BodyFont, 9f);
            Font head = Theme.SharedFont(p.HeaderFont, p.HeaderSize);
            foreach (Card c in new Card[] { gGeneral, gReading, gBattery, gDiag, gStyle, gUpdates, gAbout, gCharge }) c.Title.Font = head;
            BackColor = p.Bg;
            ForeColor = p.Fg;
            Style(this, p.Bg);
            EnableAlert();
            tabs.Measure();
            ResumeLayout(true);
            Arrange();
            Theme.ApplyTitleBar(this);
            Theme.ApplyNative(pages, false);
            Invalidate(true);
        }

        // back: colour behind the controls of this parent (page or card).
        void Style(Control parent, Color back)
        {
            Palette p = Theme.P;
            foreach (Control c in parent.Controls)
            {
                Card card = parent as Card;
                c.ForeColor = card != null && c == card.Title ? p.HeaderFg : (c.Tag as string) == "hint" || c == kFooter ? p.Sub : p.Fg;
                c.BackColor = c is Card || c is StatusCard ? p.Surface : c is ComboBox || c is NumericUpDown ? p.Input : back;
                if (c is ComboBox) Theme.ApplyNative(c, true);
                LinkLabel k = c as LinkLabel;
                if (k != null) k.LinkColor = k.ActiveLinkColor = k.VisitedLinkColor = p.Accent;
                if (!(c is NumericUpDown)) Style(c, c.BackColor);     // the number box colours its own parts
            }
        }
        protected override void OnHandleCreated(EventArgs e)
        {
            base.OnHandleCreated(e);
            Theme.ApplyTitleBar(this);
        }

        // ---- Live updates ----
        void OnHostChanged(object sender, EventArgs e)
        {
            if (IsDisposed) return;
            if (InvokeRequired) { BeginInvoke(new EventHandler(OnHostChanged), sender, e); return; }
            LoadValues();
        }

        void OnLangChanged(object sender, EventArgs e)
        {
            ApplyTexts();
            LoadValues();
        }

        void OnThemeChanged(object sender, EventArgs e)
        {
            ApplyTheme();
        }

        protected override void OnFormClosed(FormClosedEventArgs e)
        {
            Unsubscribe();
            base.OnFormClosed(e);
        }

        protected override void Dispose(bool disposing)
        {
            if (disposing) Unsubscribe();
            base.Dispose(disposing);
        }

        void Unsubscribe()
        {
            host.StateChanged -= OnHostChanged;
            Lang.Changed -= OnLangChanged;
            Theme.Changed -= OnThemeChanged;
        }

        // Tab 0 = General, 1 = Styles, 2 = About.
        public void ShowTab(int index)
        {
            tabs.Selected = index;
            ShowPage(index);
        }

        void Open(string target)
        {
            try { Process.Start(new ProcessStartInfo(target) { UseShellExecute = true }); }
            catch (Exception ex)
            {
                MessageBox.Show(this, Lang.F("Err.OpenLink", ex.Message), Lang.T("App.Name"), MessageBoxButtons.OK, MessageBoxIcon.Warning);
            }
        }

        // Folders are opened with explorer.exe directly: ShellExecute on a folder path depends on the "Folder"
        // shell association, which can be broken or hijacked (error "not found", then later clicks do nothing).
        void OpenFolder(string folder)
        {
            try
            {
                folder = Path.GetFullPath(folder);
                Directory.CreateDirectory(folder);
                if (!Directory.Exists(folder)) throw new DirectoryNotFoundException(folder);
                string explorer = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.Windows), "explorer.exe");
                string log = Logger.FilePath;
                string args = File.Exists(log) ? "/select,\"" + log + "\"" : "\"" + folder + "\"";
                Process.Start(new ProcessStartInfo(explorer, args) { UseShellExecute = false });
            }
            catch (Exception ex)
            {
                MessageBox.Show(this, Lang.F("Err.OpenFolder", folder, ex.Message), Lang.T("App.Name"), MessageBoxButtons.OK, MessageBoxIcon.Warning);
            }
        }
    }
}
