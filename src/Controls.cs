using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Windows.Forms;

namespace MouseBatteryTray
{
    // ------------------------------------------------------------------
    //  Controls of the settings window, drawn in the current visual style.
    //  They derive from the standard ones, so keyboard use and screen readers keep working.
    // ------------------------------------------------------------------
    static class Draw
    {
        public const TextFormatFlags Wrap = TextFormatFlags.WordBreak | TextFormatFlags.NoPrefix;

        public static float Scale(Graphics g) { return g.DpiX / 96f; }

        public static Size Text(string text, Font font, int width)
        {
            return TextRenderer.MeasureText(text, font, new Size(Math.Max(1, width), int.MaxValue), Wrap);
        }

        // Radius of small controls (switch, list, number) in the current style.
        public static float ControlRadius(Palette p, float height, float s)
        {
            return p.Square ? 0 : p.Radius >= 99 ? Math.Min(height / 2f, 10 * s) : Math.Max(3, p.Radius) * s;
        }

        // Rounded surface behind a group of settings.
        public static void Card(Graphics g, Rectangle r, Color back, Palette p)
        {
            float s = Scale(g), line = Math.Max(1f, (float)Math.Round(s));
            g.Clear(back);
            g.SmoothingMode = SmoothingMode.AntiAlias;
            g.PixelOffsetMode = PixelOffsetMode.HighQuality;
            RectangleF f = new RectangleF(r.X + line / 2f, r.Y + line / 2f, r.Width - line, r.Height - line);
            using (GraphicsPath path = Ui.RoundRect(f, p.Square ? 0 : Math.Max(6, Math.Min(12, p.CardRadius)) * s))
            {
                using (SolidBrush b = new SolidBrush(p.Surface)) g.FillPath(b, path);
                if (!p.CardRows)
                    using (Pen pen = new Pen(Theme.Mix(p.Border, p.Surface, 0.45f), line)) g.DrawPath(pen, path);
            }
        }

        // Frame of a list or a number box.
        public static void Input(Graphics g, Rectangle r, Color back, Palette p, bool hot, bool focused, bool enabled)
        {
            float s = Scale(g), line = Math.Max(1f, (float)Math.Round(s));
            g.Clear(back);
            g.SmoothingMode = SmoothingMode.AntiAlias;
            g.PixelOffsetMode = PixelOffsetMode.HighQuality;
            RectangleF f = new RectangleF(r.X + line / 2f, r.Y + line / 2f, r.Width - line, r.Height - line);
            using (GraphicsPath path = Ui.RoundRect(f, Math.Min(ControlRadius(p, r.Height, s), 6 * s)))
            {
                using (SolidBrush b = new SolidBrush(p.Input)) g.FillPath(b, path);
                Color c = !enabled ? Theme.Mix(p.Border, p.Surface, 0.5f) : focused ? p.Accent : hot ? p.Sub : p.Border;
                using (Pen pen = new Pen(c, line)) g.DrawPath(pen, path);
            }
        }

        public static void Chevron(Graphics g, float cx, float cy, float w, bool up, Color c, float s)
        {
            float h = w / 2f * (up ? -1 : 1);
            using (Pen pen = new Pen(c, Math.Max(1.2f, 1.4f * s)))
            {
                pen.StartCap = pen.EndCap = LineCap.Round;
                pen.LineJoin = LineJoin.Round;
                g.DrawLines(pen, new PointF[] { new PointF(cx - w / 2f, cy - h / 2f), new PointF(cx, cy + h / 2f), new PointF(cx + w / 2f, cy - h / 2f) });
            }
        }
    }

    // On/off switch: text on the left, switch on the right. The whole row can be clicked.
    class Toggle : CheckBox
    {
        readonly Timer timer = new Timer();
        bool hot;
        float knob;      // 0 = off, 1 = on (moves during the animation)

        public Toggle()
        {
            SetStyle(ControlStyles.UserPaint | ControlStyles.AllPaintingInWmPaint | ControlStyles.OptimizedDoubleBuffer | ControlStyles.ResizeRedraw, true);
            AutoSize = false;
            timer.Interval = 15;
            timer.Tick += delegate
            {
                float target = Checked ? 1f : 0f;
                knob += Math.Sign(target - knob) * 0.14f;
                if (Math.Abs(target - knob) < 0.15f) { knob = target; timer.Stop(); }
                Invalidate();
            };
        }

        static int SwitchWidth(float s) { return (int)Math.Round(40 * s); }

        public int HeightFor(int width, float s)
        {
            int text = Draw.Text(Text, Font, width - SwitchWidth(s) - (int)(14 * s)).Height;
            return Math.Max((int)Math.Round(32 * s), text + (int)(8 * s));
        }

        protected override void OnCheckedChanged(EventArgs e)
        {
            if (IsHandleCreated && Visible && SystemInformation.UIEffectsEnabled) timer.Start();
            else { knob = Checked ? 1f : 0f; Invalidate(); }
            base.OnCheckedChanged(e);
        }

        protected override void OnMouseEnter(EventArgs e) { hot = true; Invalidate(); base.OnMouseEnter(e); }
        protected override void OnMouseLeave(EventArgs e) { hot = false; Invalidate(); base.OnMouseLeave(e); }

        protected override void OnPaint(PaintEventArgs e)
        {
            Palette p = Theme.P;
            Graphics g = e.Graphics;
            float s = Draw.Scale(g);
            g.Clear(Parent != null ? Parent.BackColor : p.Surface);
            g.SmoothingMode = SmoothingMode.AntiAlias;
            g.PixelOffsetMode = PixelOffsetMode.HighQuality;

            int sw = SwitchWidth(s);
            int tw = Width - sw - (int)(14 * s);
            Size ts = Draw.Text(Text, Font, tw);
            TextRenderer.DrawText(g, Text, Font, new Rectangle(-(int)(3 * s), (Height - ts.Height) / 2, tw, ts.Height), Enabled ? p.Fg : p.Sub, Draw.Wrap);

            float h = 20 * s, line = Math.Max(1f, (float)Math.Round(1.2f * s));
            RectangleF r = new RectangleF(Width - sw + line / 2f, (Height - h) / 2f, sw - line, h);
            float radius = p.Square ? 0 : p.Gloss ? 4 * s : h / 2f;
            Color offFill = hot ? p.Hover : p.Input, on = hot ? Theme.Mix(p.Accent, p.Fg, 0.12f) : p.Accent;
            using (GraphicsPath path = Ui.RoundRect(r, radius))
            {
                using (SolidBrush b = new SolidBrush(Theme.Mix(offFill, on, knob))) g.FillPath(b, path);
                using (Pen pen = new Pen(Theme.Mix(p.Sub, on, knob), line)) g.DrawPath(pen, path);
            }
            float d = (hot ? 14 : 12) * s, inset = (h - d) / 2f;
            RectangleF k = new RectangleF(r.X + inset + (r.Width - 2 * inset - d) * knob, r.Y + inset, d, d);
            using (GraphicsPath kp = Ui.RoundRect(k, p.Square ? 0 : p.Gloss ? 3 * s : d / 2f))
            using (SolidBrush b = new SolidBrush(Theme.Mix(p.Sub, p.OnAccent, knob))) g.FillPath(b, kp);

            if (Focused && ShowFocusCues)
                using (GraphicsPath fp = Ui.RoundRect(RectangleF.Inflate(r, 3 * s, 3 * s), radius > 0 ? radius + 3 * s : 0))
                using (Pen pen = new Pen(p.Fg, line)) { g.SetClip(ClientRectangle); g.DrawPath(pen, fp); }
        }

        protected override void Dispose(bool disposing)
        {
            if (disposing) timer.Dispose();
            base.Dispose(disposing);
        }
    }

    // Drop-down list.
    class StyledCombo : ComboBox
    {
        bool hot;

        public StyledCombo()
        {
            SetStyle(ControlStyles.UserPaint | ControlStyles.AllPaintingInWmPaint | ControlStyles.OptimizedDoubleBuffer | ControlStyles.ResizeRedraw, true);
            DropDownStyle = ComboBoxStyle.DropDownList;
            DrawMode = DrawMode.OwnerDrawFixed;
            FlatStyle = FlatStyle.Flat;
        }

        protected override void OnMouseEnter(EventArgs e) { hot = true; Invalidate(); base.OnMouseEnter(e); }
        protected override void OnMouseLeave(EventArgs e) { hot = false; Invalidate(); base.OnMouseLeave(e); }
        protected override void OnSelectedIndexChanged(EventArgs e) { Invalidate(); base.OnSelectedIndexChanged(e); }
        protected override void OnDropDown(EventArgs e) { Invalidate(); base.OnDropDown(e); }
        protected override void OnDropDownClosed(EventArgs e) { Invalidate(); base.OnDropDownClosed(e); }
        protected override void OnGotFocus(EventArgs e) { Invalidate(); base.OnGotFocus(e); }
        protected override void OnLostFocus(EventArgs e) { Invalidate(); base.OnLostFocus(e); }
        protected override void OnEnabledChanged(EventArgs e) { Invalidate(); base.OnEnabledChanged(e); }

        protected override void OnPaint(PaintEventArgs e)
        {
            Palette p = Theme.P;
            Graphics g = e.Graphics;
            float s = Draw.Scale(g);
            Draw.Input(g, ClientRectangle, Parent != null ? Parent.BackColor : p.Surface, p, hot, Focused || DroppedDown, Enabled);
            int pad = (int)(9 * s), arrow = (int)(26 * s);
            string text = SelectedIndex >= 0 ? GetItemText(Items[SelectedIndex]) : "";
            TextRenderer.DrawText(g, text, Font, new Rectangle(pad, 0, Width - pad - arrow, Height), Enabled ? p.Fg : p.Sub,
                TextFormatFlags.Left | TextFormatFlags.VerticalCenter | TextFormatFlags.SingleLine | TextFormatFlags.EndEllipsis | TextFormatFlags.NoPrefix | TextFormatFlags.NoPadding);
            Draw.Chevron(g, Width - arrow / 2f - s, Height / 2f, 9 * s, false, Enabled ? p.Sub : p.Border, s);
        }

        protected override void OnDrawItem(DrawItemEventArgs e)
        {
            if (e.Index < 0) return;
            Palette p = Theme.P;
            float s = Draw.Scale(e.Graphics);
            bool sel = (e.State & DrawItemState.Selected) != 0;
            using (SolidBrush b = new SolidBrush(sel ? p.MenuHover : p.Input)) e.Graphics.FillRectangle(b, e.Bounds);
            Color text = sel && !p.MenuHoverText.IsEmpty ? p.MenuHoverText : p.Fg;
            Rectangle r = new Rectangle(e.Bounds.X + (int)(8 * s), e.Bounds.Y, e.Bounds.Width - (int)(10 * s), e.Bounds.Height);
            TextRenderer.DrawText(e.Graphics, GetItemText(Items[e.Index]), Font, r, text,
                TextFormatFlags.Left | TextFormatFlags.VerticalCenter | TextFormatFlags.SingleLine | TextFormatFlags.EndEllipsis | TextFormatFlags.NoPrefix | TextFormatFlags.NoPadding);
        }
    }

    // Number box: the standard control, with its frame and arrows redrawn.
    class NumberBox : NumericUpDown
    {
        readonly Control arrows;
        int hotArrow = -1;

        public NumberBox()
        {
            BorderStyle = BorderStyle.FixedSingle;
            TextAlign = HorizontalAlignment.Center;
            arrows = Controls[0];
            arrows.Paint += PaintArrows;
            arrows.MouseMove += delegate(object sender, MouseEventArgs e) { SetHot(e.Y < arrows.Height / 2 ? 0 : 1); };
            arrows.MouseLeave += delegate { SetHot(-1); };
        }

        void SetHot(int i)
        {
            if (i == hotArrow) return;
            hotArrow = i;
            arrows.Invalidate();
        }

        protected override void OnEnter(EventArgs e) { base.OnEnter(e); Invalidate(); }
        protected override void OnLeave(EventArgs e) { base.OnLeave(e); Invalidate(); }
        protected override void OnEnabledChanged(EventArgs e) { base.OnEnabledChanged(e); Invalidate(true); }

        protected override void OnPaint(PaintEventArgs e)
        {
            Draw.Input(e.Graphics, ClientRectangle, Parent != null ? Parent.BackColor : Theme.P.Surface, Theme.P, false, ContainsFocus, Enabled);
        }

        void PaintArrows(object sender, PaintEventArgs e)
        {
            Palette p = Theme.P;
            Graphics g = e.Graphics;
            float s = Draw.Scale(g), h = arrows.Height / 2f;
            g.Clear(p.Input);
            if (hotArrow >= 0 && Enabled)
                using (SolidBrush b = new SolidBrush(p.Hover)) g.FillRectangle(b, 0, hotArrow * h, arrows.Width, h);
            g.SmoothingMode = SmoothingMode.AntiAlias;
            Color c = Enabled ? p.Sub : p.Border;
            Draw.Chevron(g, arrows.Width / 2f - 0.5f, h * 0.55f, 6.5f * s, true, hotArrow == 0 && Enabled ? p.Fg : c, s);
            Draw.Chevron(g, arrows.Width / 2f - 0.5f, h * 1.42f, 6.5f * s, false, hotArrow == 1 && Enabled ? p.Fg : c, s);
        }
    }

    // Group of settings: a title, then rows (text on the left, control on the right, or one control over the whole width).
    class Card : Panel
    {
        class Item { public Control Left, Right; public bool Hidden; }
        readonly List<Item> items = new List<Item>();
        public readonly Label Title = new Label();

        public Card()
        {
            SetStyle(ControlStyles.UserPaint | ControlStyles.AllPaintingInWmPaint | ControlStyles.OptimizedDoubleBuffer | ControlStyles.ResizeRedraw, true);
            Title.UseMnemonic = false;
            Controls.Add(Title);
        }

        public Card Add(Control left, Control right)
        {
            Item i = new Item();
            i.Left = left;
            i.Right = right;
            items.Add(i);
            Controls.Add(left);
            if (right != null) Controls.Add(right);
            return this;
        }

        // Shows or hides a whole row (call Arrange afterwards).
        public void ShowRow(Control left, bool on)
        {
            foreach (Item i in items)
            {
                if (i.Left != left) continue;
                i.Hidden = !on;
                i.Left.Visible = on;
                if (i.Right != null) i.Right.Visible = on;
            }
        }

        static bool IsHint(Control c) { return (c.Tag as string) == "hint"; }

        static Size Measure(Control c, int width, float s)
        {
            Toggle t = c as Toggle;
            if (t != null) return new Size(width, t.HeightFor(width, s));
            if (c is Label)
            {
                Size z = Draw.Text(c.Text, c.Font, width);
                return new Size(Math.Min(width, z.Width + (int)(4 * s)), z.Height + 1);
            }
            if (c is Button) return c.GetPreferredSize(Size.Empty);
            return c.Size;
        }

        // Places everything for this width and returns the height needed.
        public int Arrange(int width, float s)
        {
            int px = (int)Math.Round(16 * s), py = (int)Math.Round(12 * s), gap = (int)Math.Round(10 * s);
            int inner = width - 2 * px, y = py;
            Size t = Draw.Text(Title.Text, Title.Font, inner);
            Title.SetBounds(px - (int)(3 * s), y, inner, t.Height + 1);
            y += t.Height + (int)Math.Round(5 * s);
            foreach (Item i in items)
            {
                if (i.Hidden) continue;
                Size r = i.Right != null ? Measure(i.Right, inner / 2, s) : Size.Empty;
                Size l = Measure(i.Left, i.Right != null ? inner - r.Width - gap : inner, s);
                bool text = i.Right == null && i.Left is Label;
                int h = Math.Max(Math.Max(l.Height, r.Height), text ? 0 : (int)Math.Round(32 * s));
                if (i.Left is Button || i.Right is Button) h += (int)Math.Round(6 * s);
                int lx = i.Left is Label ? px - (int)(3 * s) : px;     // labels have a small inner margin
                i.Left.SetBounds(lx, y + (h - l.Height) / 2, l.Width, l.Height);
                if (i.Right != null) i.Right.SetBounds(px + inner - r.Width, y + (h - r.Height) / 2, r.Width, r.Height);
                y += h + (int)Math.Round((IsHint(i.Left) ? 5 : 3) * s);
            }
            return y + py - (int)Math.Round(3 * s);
        }

        protected override void OnPaintBackground(PaintEventArgs e)
        {
            Draw.Card(e.Graphics, ClientRectangle, Parent != null ? Parent.BackColor : Theme.Bg, Theme.P);
        }

        protected override void OnPaint(PaintEventArgs e) { }
    }

    // Top of the General page: battery, name, state and level of the displayed mouse.
    class StatusCard : Control
    {
        public Reading Current = new Reading();
        public DeviceTrack Track;
        public string Times = "";        // last and next reading
        public Button Action;            // button placed on the right

        public StatusCard()
        {
            SetStyle(ControlStyles.UserPaint | ControlStyles.AllPaintingInWmPaint | ControlStyles.OptimizedDoubleBuffer | ControlStyles.ResizeRedraw, true);
            TabStop = false;
        }

        protected override void OnPaint(PaintEventArgs e)
        {
            Palette p = Theme.P;
            Graphics g = e.Graphics;
            float s = Draw.Scale(g);
            Draw.Card(g, ClientRectangle, Parent != null ? Parent.BackColor : p.Bg, p);

            bool ok = Current.State == MouseState.Ok, charging = ok && Current.Charging;
            bool settling = DetailsForm.IsSettling(Current, Track);
            bool live = ok && !settling && (!charging || !Current.VoltageBased || Current.Full);
            Reading known = live ? Current : Track != null ? Track.LastTrusted : null;
            int level = known == null ? -1 : live && Current.Full ? 100 : known.Percent;

            // Battery
            RectangleF body = new RectangleF(20 * s, Height / 2f - 16 * s, 60 * s, 32 * s);
            float line = 2 * s;
            using (GraphicsPath path = Ui.RoundRect(body, p.Square ? 0 : 7 * s))
            using (Pen pen = new Pen(level < 0 && !charging ? p.Border : p.Sub, line)) g.DrawPath(pen, path);
            using (SolidBrush b = new SolidBrush(level < 0 && !charging ? p.Border : p.Sub))
            using (GraphicsPath nub = Ui.RoundRect(new RectangleF(body.Right + 2.5f * s, body.Y + 10 * s, 4 * s, 12 * s), p.Square ? 0 : 1.5f * s)) g.FillPath(b, nub);
            RectangleF inner = RectangleF.Inflate(body, -4.5f * s, -4.5f * s);
            float width = charging && Current.VoltageBased ? inner.Width : level > 0 ? Math.Max(5 * s, inner.Width * level / 100f) : 0;
            Color fill = charging && !Current.Full ? Ui.ChargeBlue : live ? Ui.LevelColor(level, false) : p.Border;
            if (width > 0)
                using (GraphicsPath path = Ui.RoundRect(new RectangleF(inner.X, inner.Y, width, inner.Height), p.Square ? 0 : Math.Min(3.5f * s, width / 2f)))
                using (SolidBrush b = new SolidBrush(fill)) g.FillPath(b, path);
            if (charging) g.FillPolygon(Brushes.White, Ui.Bolt(new RectangleF(body.X + body.Width / 2f - 7 * s, body.Y + 5 * s, 14 * s, 22 * s)));

            // Level, left of the button
            int right = Action != null ? Action.Left - (int)(22 * s) : Width - (int)(20 * s);
            int left = (int)(102 * s);
            string pct = level < 0 ? "—" : Lang.Pct(level);
            TextFormatFlags one = TextFormatFlags.SingleLine | TextFormatFlags.NoPrefix | TextFormatFlags.NoPadding | TextFormatFlags.EndEllipsis;
            using (Font big = Theme.MakeFont(p.BigFont, 24f))
            {
                Size z = TextRenderer.MeasureText(g, pct, big, Size.Empty, one & ~TextFormatFlags.EndEllipsis);
                TextRenderer.DrawText(g, pct, big, new Rectangle(right - z.Width, 0, z.Width, Height), live && level >= 0 ? p.Fg : p.Sub, (one & ~TextFormatFlags.EndEllipsis) | TextFormatFlags.VerticalCenter);
                right -= z.Width + (int)(12 * s);
            }

            // Name, state, times
            string name = Current.Name.Length > 0 ? Current.Name : Track != null ? Track.Name : Lang.T("NoMouse");
            string state = Current.Name.Length > 0 || Track != null ? DetailsForm.StateText(Current, Track, settling) : "";
            if (!live && level >= 0 && !charging && !settling) state += " · " + Lang.T("LastKnown");
            using (Font title = Theme.MakeFont(p.TitleFont, 12f))
            {
                int h1 = TextRenderer.MeasureText(g, name, title, Size.Empty, one).Height, h2 = Font.Height, sp = (int)(2 * s);
                int lines = (state.Length > 0 ? 1 : 0) + (Times.Length > 0 ? 1 : 0);
                int y = (Height - h1 - lines * (h2 + sp)) / 2;
                TextRenderer.DrawText(g, name, title, new Rectangle(left, y, right - left, h1), p.Fg, one);
                y += h1 + sp;
                if (state.Length > 0)
                {
                    float d = 7 * s;
                    using (SolidBrush b = new SolidBrush(live || charging ? fill : p.Sub)) g.FillEllipse(b, left + s, y + (h2 - d) / 2f + s * 0.5f, d, d);
                    TextRenderer.DrawText(g, state, Font, new Rectangle(left + (int)(14 * s), y, right - left - (int)(14 * s), h2), p.Fg, one);
                    y += h2 + sp;
                }
                if (Times.Length > 0) TextRenderer.DrawText(g, Times, Font, new Rectangle(left, y, right - left, h2), p.Sub, one);
            }
            AccessibleName = name + ", " + state + ", " + pct;
        }
    }
}
