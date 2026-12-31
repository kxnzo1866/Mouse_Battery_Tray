using System;
using System.Collections.Generic;
using System.Drawing;
using System.Text;
using System.Threading;
using System.Threading.Tasks;
using System.Windows.Forms;
using Microsoft.Win32;

namespace MouseBatteryTray
{
    // ------------------------------------------------------------------
    //  Notification area icon
    // ------------------------------------------------------------------
    class TrayContext : ApplicationContext, IAppHost
    {
        const int SettleMinutes = 5;

        readonly NotifyIcon tray = new NotifyIcon();
        readonly ContextMenuStrip menu = new ContextMenuStrip();
        readonly DetailsForm details = new DetailsForm();
        readonly System.Windows.Forms.Timer timer = new System.Windows.Forms.Timer();       // regular readings
        readonly System.Windows.Forms.Timer soonTimer = new System.Windows.Forms.Timer();   // reading soon after an event
        readonly TaskScheduler ui;
        readonly SynchronizationContext uiContext;
        readonly ToolStripMenuItem itemHeader, itemDetails, itemRefresh, itemDevices, itemSettings, itemStartup, itemAlert, itemIconPercent, itemExit;
        readonly DeviceWatcher watcher;
        SettingsForm settings;
        EventWaitHandle showEvent;
        RegisteredWaitHandle showWait;

        readonly List<DeviceTrack> tracks = new List<DeviceTrack>();
        List<Reading> lastReadings = new List<Reading>();
        string selectedKey;          // "" = automatic
        string autoKey = "";         // mouse shown last in automatic mode
        bool busy, pendingRefresh;
        string soonReason = "";
        DateTime lastRefresh = DateTime.MinValue, nextRefresh = DateTime.MinValue;
        Dictionary<string, Reading> baseline = new Dictionary<string, Reading>();   // last readings that counted as a change
        int stableReads;             // consecutive readings without change
        Icon currentIcon;
        string iconKey = "";         // what the current icon shows: redrawn only when it changes
        int iconLevel;
        IconMode iconMode = IconMode.Empty;

        public event EventHandler StateChanged;

        public TrayContext()
        {
            if (SynchronizationContext.Current == null)
                SynchronizationContext.SetSynchronizationContext(new WindowsFormsSynchronizationContext());
            uiContext = SynchronizationContext.Current;
            ui = TaskScheduler.FromCurrentSynchronizationContext();
            Logger.Enabled = AppSettings.LogEnabled;
            Logger.Write("Mouse Battery Tray " + Updater.Format(Updater.Current) + " started (" +
                         (AppSettings.IsPortable ? "portable" : "standard") + ", " + Application.ExecutablePath + ")");
            Lang.Set(AppSettings.Language);
            Theme.Mode = Theme.Normalize(AppSettings.Theme);
            Theme.SetStyle(AppSettings.VisualStyle, AppSettings.Effects);
            selectedKey = AppSettings.SelectedDevice;

            itemHeader = new ToolStripMenuItem();
            itemHeader.Enabled = false;
            itemHeader.Tag = "header";
            itemDetails = new ToolStripMenuItem("", null, delegate { ShowDetails(); });
            itemRefresh = new ToolStripMenuItem("", null, delegate { RefreshNow(); });
            itemDevices = new ToolStripMenuItem();
            itemSettings = new ToolStripMenuItem("", null, delegate { ShowSettings(); });
            itemStartup = new ToolStripMenuItem("", null, delegate { ToggleStartup(); });
            itemAlert = new ToolStripMenuItem("", null, delegate { SetAlert(!AppSettings.AlertEnabled, AppSettings.AlertLevel); });
            itemIconPercent = new ToolStripMenuItem("", null, delegate { SetIconPercent(!AppSettings.IconPercent); });
            itemExit = new ToolStripMenuItem("", null, delegate { ExitThread(); });
            menu.Items.Add(itemHeader);
            menu.Items.Add(new ToolStripSeparator());
            menu.Items.Add(itemDetails);
            menu.Items.Add(itemRefresh);
            menu.Items.Add(itemDevices);
            menu.Items.Add(itemSettings);
            menu.Items.Add(new ToolStripSeparator());
            menu.Items.Add(itemStartup);
            menu.Items.Add(itemAlert);
            menu.Items.Add(itemIconPercent);
            menu.Items.Add(new ToolStripSeparator());
            menu.Items.Add(itemExit);
            menu.ImageScalingSize = SystemInformation.SmallIconSize;
            foreach (ToolStripItem i in menu.Items)
                if (i is ToolStripMenuItem) i.Padding = MenuPadding;
            StyleMenu();
            menu.HandleCreated += delegate { Theme.ApplyMenuWindow(menu); };
            itemDevices.DropDown.HandleCreated += delegate { Theme.ApplyMenuWindow(itemDevices.DropDown); };
            menu.Opening += delegate
            {
                itemStartup.Checked = AppSettings.StartupEnabled();
                itemAlert.Checked = AppSettings.AlertEnabled;
                itemAlert.Text = Lang.F("Menu.Alert", Lang.Pct(AppSettings.AlertLevel));
                itemIconPercent.Checked = AppSettings.IconPercent;
                FillDeviceMenu();
            };

            tray.ContextMenuStrip = menu;
            tray.MouseClick += delegate(object sender, MouseEventArgs e)
            {
                if (e.Button != MouseButtons.Left) return;
                if (details.Visible) { details.Hide(); return; }
                // Clicking the icon first closes the window (focus loss): do not reopen it right away.
                if ((DateTime.UtcNow - details.HiddenAt).TotalMilliseconds < 300) return;
                ShowDetails();
            };
            details.SettingsRequested += delegate { details.Hide(); ShowSettings(); };

            Lang.Changed += OnLangChanged;
            Theme.Changed += OnThemeChanged;
            SystemEvents.UserPreferenceChanged += OnWindowsPreferenceChanged;
            SystemEvents.PowerModeChanged += OnPowerModeChanged;
            SystemEvents.SessionSwitch += OnSessionSwitch;
            watcher = new DeviceWatcher();
            watcher.Changed += OnDeviceChanged;
            ListenForSecondLaunch();

            ApplyMenuTexts();
            Apply(new List<Reading>());
            tray.Visible = true;

            timer.Tick += delegate { timer.Stop(); RefreshNow("timer"); };
            soonTimer.Tick += delegate { soonTimer.Stop(); RefreshNow(soonReason); };
            RefreshNow("start");
        }

        // ---- Reading again after an event, instead of waiting for the next regular reading ----

        // Several events often come in a row (a receiver exposes several interfaces): they are merged into one reading.
        void ReadSoon(int delayMs, string reason)
        {
            stableReads = 0;
            soonReason = reason;
            soonTimer.Stop();
            soonTimer.Interval = delayMs;
            soonTimer.Start();
        }

        // SystemEvents may be raised on another thread: hand the work over to the UI thread.
        void OnPowerModeChanged(object sender, PowerModeChangedEventArgs e)
        {
            if (e.Mode != PowerModes.Resume) return;
            uiContext.Post(delegate { Logger.Write("PC resumed from sleep"); ReadSoon(5000, "resume from sleep"); }, null);
        }

        // Laptops with modern standby do not always report a resume: unlocking the session also triggers a reading.
        void OnSessionSwitch(object sender, SessionSwitchEventArgs e)
        {
            if (e.Reason != SessionSwitchReason.SessionUnlock) return;
            uiContext.Post(delegate { Logger.Write("Session unlocked"); ReadSoon(2000, "session unlocked"); }, null);
        }

        // A receiver or a mouse was plugged in or out. A new device needs a moment before it answers.
        void OnDeviceChanged(string path, bool arrived)
        {
            Logger.Write("Device " + (arrived ? "connected: " : "removed: ") + path);
            ReadSoon(arrived ? 2500 : 1000, arrived ? "device connected" : "device removed");
        }

        // A second launch of the exe does not start another copy: it asks this one to show its settings.
        void ListenForSecondLaunch()
        {
            try
            {
                showEvent = new EventWaitHandle(false, EventResetMode.AutoReset, Program.ShowEventName);
                showWait = ThreadPool.RegisterWaitForSingleObject(showEvent, delegate
                {
                    uiContext.Post(delegate { Logger.Write("Second launch: showing the settings"); ShowSettings(); }, null);
                }, null, -1, false);
            }
            catch (Exception e) { Logger.Write("Second-launch signal unavailable: " + e.Message); }
        }

        void ApplyMenuTexts()
        {
            itemDetails.Text = Lang.T("Menu.ShowDetails");
            itemRefresh.Text = Lang.T("Menu.Refresh");
            itemDevices.Text = Lang.T("Menu.Mouse");
            itemSettings.Text = Lang.T("Menu.Settings");
            itemStartup.Text = Lang.T("Menu.Startup");
            itemAlert.Text = Lang.F("Menu.Alert", Lang.Pct(AppSettings.AlertLevel));
            itemIconPercent.Text = Lang.T("Menu.IconPercent");
            itemExit.Text = Lang.T("Menu.Exit");
            FillDeviceMenu();
        }

        void OnLangChanged(object sender, EventArgs e)
        {
            ApplyMenuTexts();
            Render();
        }

        void OnThemeChanged(object sender, EventArgs e)
        {
            StyleMenu();
            Theme.ApplyMenuWindow(menu);
            Theme.ApplyMenuWindow(itemDevices.DropDown);
        }

        // Taller lines, easier to aim at.
        static Padding MenuPadding { get { return new Padding(0, SystemInformation.SmallIconSize.Height / 6, 0, SystemInformation.SmallIconSize.Height / 6); } }

        void StyleMenu()
        {
            menu.Renderer = Theme.MenuRenderer();
            menu.Font = Theme.MenuFont();
            itemDevices.DropDown.Font = menu.Font;
            itemHeader.Font = Theme.SharedFont(Theme.P.TitleFont, 9.5f);
            UpdateHeaderImage();
        }

        // Battery shown next to the mouse name, for a light or dark menu (the tray icon follows the taskbar).
        void UpdateHeaderImage()
        {
            Image old = itemHeader.Image;
            using (Icon ic = Ui.MakeIcon(iconLevel, iconMode, SystemInformation.SmallIconSize.Width, Theme.Dark)) itemHeader.Image = ic.ToBitmap();
            if (old != null) old.Dispose();
        }

        // Windows switched between light and dark (or changed its accent colour / transparency):
        // follow it, and redraw the tray icon.
        void OnWindowsPreferenceChanged(object sender, UserPreferenceChangedEventArgs e)
        {
            if (e.Category != UserPreferenceCategory.General) return;
            uiContext.Post(delegate
            {
                if (!Theme.WindowsLookChanged()) return;
                Theme.Notify();
                Render();
            }, null);
        }

        void RaiseStateChanged()
        {
            if (StateChanged != null) StateChanged(this, EventArgs.Empty);
        }

        // "Mouse to display" submenu: automatic, or one of the mice seen since the app started.
        void FillDeviceMenu()
        {
            itemDevices.DropDownItems.Clear();
            ToolStripMenuItem auto = new ToolStripMenuItem(Lang.T("Menu.Automatic"));
            auto.Checked = selectedKey.Length == 0;
            auto.Click += delegate { SelectDevice(""); };
            auto.Padding = MenuPadding;
            itemDevices.DropDownItems.Add(auto);
            if (tracks.Count > 0) itemDevices.DropDownItems.Add(new ToolStripSeparator());
            foreach (DeviceTrack t in tracks)
            {
                string key = t.Key;
                ToolStripMenuItem it = new ToolStripMenuItem(t.Name);
                it.Checked = selectedKey == key;
                it.Padding = MenuPadding;
                it.Click += delegate { SelectDevice(key); };
                itemDevices.DropDownItems.Add(it);
            }
            // Saved choice not seen since the app started.
            if (selectedKey.Length > 0 && FindTrack(selectedKey) == null)
            {
                ToolStripMenuItem absent = new ToolStripMenuItem(Lang.F("Menu.MouseAbsent", DeviceTrack.NameFromKey(selectedKey)));
                absent.Checked = true;
                absent.Padding = MenuPadding;
                itemDevices.DropDownItems.Add(absent);
            }
            itemDevices.Visible = tracks.Count > 1 || selectedKey.Length > 0;
        }

        void ShowDetails()
        {
            details.ShowNearTray();
            RefreshNow("details opened");
        }

        // Only one settings window at a time: bring it back if it is already open.
        void ShowSettings()
        {
            if (settings == null || settings.IsDisposed)
            {
                settings = new SettingsForm(this);
                settings.Show();
            }
            else
            {
                if (settings.WindowState == FormWindowState.Minimized) settings.WindowState = FormWindowState.Normal;
                settings.Show();
            }
            settings.BringToFront();
            settings.Activate();
        }

        void ToggleStartup()
        {
            string error;
            if (!SetStartup(!AppSettings.StartupEnabled(), out error))
                MessageBox.Show(Lang.F("Err.Startup", error), Lang.T("App.Name"), MessageBoxButtons.OK, MessageBoxIcon.Warning);
        }

        // ---- IAppHost ----
        public List<DeviceTrack> Tracks { get { return tracks; } }
        public string SelectedKey { get { return selectedKey; } }
        public DateTime LastRefresh { get { return lastRefresh; } }
        public bool Busy { get { return busy; } }
        public Reading Current { get { return details.Current; } }
        public DeviceTrack CurrentTrack { get { return details.Track; } }

        public void SelectDevice(string key)
        {
            selectedKey = key;
            AppSettings.SelectedDevice = key;
            Render();
            RaiseStateChanged();
        }

        public void SetLanguage(string code)
        {
            AppSettings.Language = code;
            Lang.Set(code);
            RaiseStateChanged();
        }

        public void SetTheme(string mode)
        {
            AppSettings.Theme = mode;
            Theme.Set(mode);
            RaiseStateChanged();
        }

        public void SetVisualStyle(string style)
        {
            AppSettings.VisualStyle = style;
            Theme.SetStyle(style, Theme.Effects);
            RaiseStateChanged();
        }

        public void SetEffects(bool on)
        {
            AppSettings.Effects = on;
            Theme.SetStyle(Theme.Style, on);
            RaiseStateChanged();
        }

        public bool SetStartup(bool on, out string error)
        {
            error = null;
            try { AppSettings.SetStartup(on); }
            catch (Exception e) { error = e.Message; }
            RaiseStateChanged();
            return error == null;
        }

        public void SetAlert(bool enabled, int level)
        {
            AppSettings.AlertEnabled = enabled;
            AppSettings.AlertLevel = level;
            itemAlert.Text = Lang.F("Menu.Alert", Lang.Pct(AppSettings.AlertLevel));
            RaiseStateChanged();
        }

        public void SetInterval(int seconds)
        {
            AppSettings.IntervalSeconds = seconds;
            Schedule(false);
            RaiseStateChanged();
        }

        public void SetIconPercent(bool on)
        {
            AppSettings.IconPercent = on;
            Render();
            RaiseStateChanged();
        }

        public void SetColorLevels(int green, int yellow)
        {
            AppSettings.SetColorLevels(green, yellow);
            Render();
            RaiseStateChanged();
        }

        public bool Adaptive { get { return AppSettings.Adaptive; } }

        public void SetAdaptive(bool on)
        {
            AppSettings.Adaptive = on;
            Schedule(false);
            RaiseStateChanged();
        }

        public void SetLogging(bool on)
        {
            if (!on) Logger.Write("Diagnostic log disabled");
            AppSettings.LogEnabled = on;
            Logger.Enabled = on;
            if (on) Logger.Write("Diagnostic log enabled (Mouse Battery Tray " + Updater.Format(Updater.Current) + ")");
            RaiseStateChanged();
        }

        public DateTime NextRefresh { get { return nextRefresh; } }

        public void Exit()
        {
            ExitThread();
        }

        public void RefreshNow()
        {
            RefreshNow("manual");
        }

        void RefreshNow(string reason)
        {
            // A reading is already running: do another one right after, so the event is not missed.
            if (busy) { pendingRefresh = true; return; }
            busy = true;
            timer.Stop();
            bool log = Logger.Enabled;
            bool full = reason != "timer" && reason != "details opened";   // look for new mice after an event or on request
            Task.Factory.StartNew<Tuple<List<Reading>, StringBuilder>>(delegate
            {
                StringBuilder sb = log ? new StringBuilder() : null;
                return Tuple.Create(Devices.ReadAll(sb, full), sb);
            })
            .ContinueWith(delegate(Task<Tuple<List<Reading>, StringBuilder>> t)
            {
                busy = false;
                lastRefresh = DateTime.Now;
                List<Reading> list = t.IsFaulted ? new List<Reading>() : t.Result.Item1;
                Apply(list);
                int delay = Schedule(true);
                if (log)
                {
                    StringBuilder sb = new StringBuilder("Reading (" + reason + ")\n");
                    if (t.IsFaulted) sb.AppendLine("Exception: " + t.Exception.GetBaseException());
                    else if (t.Result.Item2 != null) sb.Append(t.Result.Item2);
                    foreach (Reading r in list) sb.AppendLine("Result: " + Describe(r));
                    if (list.Count == 0) sb.AppendLine("Result: no mouse found");
                    sb.Append("Next reading in " + delay + " s (stable readings: " + stableReads + ")");
                    Logger.Write(sb.ToString());
                }
                if (pendingRefresh) { pendingRefresh = false; ReadSoon(500, "queued event"); }
                RaiseStateChanged();
            }, ui);
        }

        static string Describe(Reading r)
        {
            return r.Name + " | " + r.State + " | " + r.Percent + "% | charging=" + r.Charging + " | full=" + r.Full +
                   " | " + r.Millivolts + " mV | " + r.Connection + (r.VoltageBased ? " | voltage-based" : "");
        }

        // ---- Pace of the regular readings ----

        // Nothing that matters changed since the baseline: same mice, same state, level within 1%.
        bool SameAsBaseline(List<Reading> readings)
        {
            if (readings.Count != baseline.Count) return false;
            foreach (Reading r in readings)
            {
                Reading b;
                if (!baseline.TryGetValue(r.Key, out b)) return false;
                if (b.State != r.State || b.Charging != r.Charging || b.Full != r.Full || Math.Abs(b.Percent - r.Percent) >= 2) return false;
            }
            return true;
        }

        // Plans the next regular reading; afterReading = a reading just finished (updates the stability count).
        int Schedule(bool afterReading)
        {
            if (afterReading)
            {
                if (SameAsBaseline(lastReadings)) stableReads++;
                else
                {
                    stableReads = 0;
                    baseline = new Dictionary<string, Reading>();
                    foreach (Reading r in lastReadings) baseline[r.Key] = r;
                }
            }
            bool allOk = lastReadings.Count > 0, charging = false, settling = false, low = false;
            foreach (Reading r in lastReadings)
            {
                if (r.State != MouseState.Ok) { allOk = false; continue; }
                if (r.Charging) charging = true;
                if (IsSettling(FindTrack(r.Key), r)) settling = true;
                if (r.Percent <= AppSettings.AlertLevel + 5) low = true;
            }
            int delay = Pacing.NextDelay(AppSettings.IntervalSeconds, AppSettings.Adaptive, allOk, charging, settling, low, stableReads);
            timer.Stop();
            timer.Interval = delay * 1000;
            timer.Start();
            nextRefresh = DateTime.Now.AddSeconds(delay);
            return delay;
        }

        // ---- Readings ----
        DeviceTrack FindTrack(string key)
        {
            foreach (DeviceTrack t in tracks) if (t.Key == key) return t;
            return null;
        }

        bool IsSettling(DeviceTrack t, Reading r)
        {
            return t != null && r.State == MouseState.Ok && !r.Charging && r.Time < t.SettleUntil;
        }

        // Updates the history of one mouse and raises its low battery alert.
        void Update(Reading r)
        {
            DeviceTrack t = FindTrack(r.Key);
            if (t == null)
            {
                t = new DeviceTrack();
                t.Key = r.Key;
                tracks.Add(t);
            }
            t.Name = r.Name;
            t.Brand = r.Brand;
            if (r.State != MouseState.Ok) return;

            // While charging, voltage-based mice overestimate their level; after unplugging the value takes
            // a few minutes to settle. The percentage is not shown during these two phases.
            t.LastOk = r;
            if (r.Charging) t.WasCharging = true;
            else
            {
                if (t.WasCharging)
                {
                    t.WasCharging = false;
                    if (r.VoltageBased) t.SettleUntil = r.Time.AddMinutes(SettleMinutes);
                }
                if (!IsSettling(t, r)) t.LastTrusted = r;
            }

            if (IsSettling(t, r)) return;
            int low = AppSettings.AlertLevel;
            if (r.Charging || r.Percent > low + 5) t.LowAlerted = false;
            else if (r.Percent <= low && !t.LowAlerted && AppSettings.AlertEnabled)
            {
                t.LowAlerted = true;
                tray.ShowBalloonTip(8000, Lang.T("Alert.Title"), Lang.F("Alert.Text", r.Name, Lang.Pct(r.Percent)), ToolTipIcon.Warning);
            }
        }

        // Chooses the mouse shown by the icon: the selected one, or in automatic mode the one shown before
        // if it is still there, otherwise the first mouse that answers. A selected mouse that has not been seen
        // since the app started does not hide the others: automatic mode applies until it shows up.
        Reading Pick(List<Reading> readings, out DeviceTrack track)
        {
            bool auto = selectedKey.Length == 0 || FindTrack(selectedKey) == null;
            string key = auto ? autoKey : selectedKey;
            Reading pick = null;
            foreach (Reading r in readings)
                if (r.Key == key && (!auto || r.State == MouseState.Ok)) pick = r;
            if (pick == null && auto)
            {
                foreach (Reading r in readings) if (pick == null && r.State == MouseState.Ok) pick = r;
                if (pick == null && readings.Count > 0) pick = readings[0];
            }
            if (pick != null)
            {
                if (auto) autoKey = pick.Key;
                track = FindTrack(pick.Key);
                return pick;
            }
            // The mouse is gone: keep showing it as not detected, with its last known level.
            track = FindTrack(key);
            Reading none = new Reading();
            if (track != null)
            {
                none.Key = track.Key;
                none.Name = track.Name;
                none.Brand = track.Brand;
            }
            return none;
        }

        void Apply(List<Reading> readings)
        {
            lastReadings = readings;
            foreach (Reading r in readings) Update(r);
            Render();
        }

        // Redraws the icon, tooltip and details window from the last readings (also after a language change).
        void Render()
        {
            DeviceTrack t;
            Reading r0 = Pick(lastReadings, out t);
            bool settling = IsSettling(t, r0);
            string name = r0.Name.Length > 0 ? r0.Name : Lang.T("NoMouse");
            Reading lastTrusted = t != null ? t.LastTrusted : null;

            string tip;
            int level = 0;
            IconMode mode;
            if (r0.State == MouseState.Ok && r0.Charging && r0.Full)
            {
                mode = IconMode.Normal;
                level = 100;
                tip = Lang.F("Tip.Charged", name, Lang.Pct(100));
            }
            else if (r0.State == MouseState.Ok && r0.Charging)
            {
                mode = IconMode.Charging;
                tip = r0.VoltageBased ? Lang.F("Tip.Charging", name) : Lang.F("Tip.ChargingPct", name, Lang.Pct(r0.Percent));
            }
            else if (settling)
            {
                mode = IconMode.Dim;
                level = r0.Percent;
                tip = Lang.F("Tip.Settling", name);
            }
            else if (r0.State == MouseState.Ok)
            {
                mode = IconMode.Normal;
                level = r0.Percent;
                tip = Lang.F("Tip.Level", name, Lang.Pct(r0.Percent));
            }
            else if (lastTrusted != null)
            {
                mode = IconMode.Dim;
                level = lastTrusted.Percent;
                tip = Lang.F(r0.State == MouseState.Asleep ? "Tip.AsleepLast" : r0.State == MouseState.Error ? "Tip.ErrorLast" : "Tip.NotDetectedLast", name, Lang.Pct(lastTrusted.Percent));
            }
            else
            {
                mode = IconMode.Empty;
                tip = r0.State == MouseState.Asleep ? Lang.F("Tip.Asleep", name)
                    : r0.State == MouseState.Error ? Lang.F("Tip.Error", name)
                    : t != null ? Lang.F("Tip.NotDetected", name)
                    : Lang.T("NoMouse");
            }

            int size = SystemInformation.SmallIconSize.Width;
            bool darkBar = Ui.IsTaskbarDark(), digits = AppSettings.IconPercent;
            string look = level + "/" + mode + "/" + size + "/" + darkBar + "/" + digits + "/" + AppSettings.GreenLevel + "/" + AppSettings.YellowLevel;
            if (look != iconKey)
            {
                iconKey = look;
                iconLevel = level;
                iconMode = mode;
                Icon old = currentIcon;
                currentIcon = Ui.MakeIcon(level, mode, size, darkBar, digits);
                tray.Icon = currentIcon;
                if (old != null) old.Dispose();
                UpdateHeaderImage();
            }
            tray.Text = tip.Length > 63 ? tip.Substring(0, 63) : tip;
            itemHeader.Text = tip;

            details.Current = r0;
            details.Track = t;
            if (details.Visible) details.Relayout();
        }

        protected override void ExitThreadCore()
        {
            Logger.Write("Mouse Battery Tray stopped");
            timer.Stop();
            soonTimer.Stop();
            SystemEvents.UserPreferenceChanged -= OnWindowsPreferenceChanged;
            SystemEvents.PowerModeChanged -= OnPowerModeChanged;
            SystemEvents.SessionSwitch -= OnSessionSwitch;
            watcher.Dispose();
            if (showWait != null) showWait.Unregister(null);
            if (showEvent != null) showEvent.Dispose();
            Lang.Changed -= OnLangChanged;
            Theme.Changed -= OnThemeChanged;
            if (settings != null && !settings.IsDisposed) settings.Close();
            tray.Visible = false;
            tray.Dispose();
            base.ExitThreadCore();
        }
    }
}
