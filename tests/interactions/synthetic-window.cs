using System;
using System.Drawing;
using System.Threading;
using System.Windows.Forms;

namespace TraceInteractionSynthetic
{
    internal static class Program
    {
        [STAThread]
        private static int Main(string[] args)
        {
            Application.EnableVisualStyles();
            Application.SetCompatibleTextRenderingDefault(false);

            string mode = args.Length > 0 ? args[0] : "target";
            int x = args.Length > 1 ? int.Parse(args[1]) : 80;
            int y = args.Length > 2 ? int.Parse(args[2]) : 80;
            int width = args.Length > 3 ? int.Parse(args[3]) : 560;
            int height = args.Length > 4 ? int.Parse(args[4]) : 400;
            string tag = args.Length > 5 ? args[5] : "";
            int lingerMs = args.Length > 6 ? int.Parse(args[6]) : 0;

            Application.Run(new SyntheticForm(mode, tag, x, y, width, height));

            // En las pruebas de cierre con proceso superviviente se mantiene el
            // proceso vivo sin ventana para distinguir target_closed de app_closed.
            if (string.Equals(mode, "target", StringComparison.OrdinalIgnoreCase) && lingerMs > 0)
            {
                Thread.Sleep(lingerMs);
            }
            return 0;
        }
    }

    internal sealed class SyntheticForm : Form
    {
        private static readonly Color TargetMagenta = Color.FromArgb(255, 0, 170);
        private static readonly Color TargetCyan = Color.FromArgb(0, 170, 255);
        private static readonly Color OtherBlue = Color.FromArgb(72, 120, 176);
        private static readonly Color ChildPurple = Color.FromArgb(64, 32, 128);
        private static readonly Color OverlayLime = Color.FromArgb(0, 255, 0);
        private static readonly Color OverlayYellow = Color.FromArgb(255, 255, 0);
        private static readonly Color OverlayDarkRed = Color.FromArgb(128, 0, 0);

        private readonly bool target;
        private readonly bool overlay;
        private readonly bool other;

        public SyntheticForm(string mode, string tag, int x, int y, int width, int height)
        {
            overlay = string.Equals(mode, "overlay", StringComparison.OrdinalIgnoreCase);
            target = string.Equals(mode, "target", StringComparison.OrdinalIgnoreCase);
            other = !overlay && !target;

            if (overlay)
            {
                Text = "TRACE-SINTETICO-SUPERPUESTO-006 Ficticio";
            }
            else if (target)
            {
                Text = "TRACE-SINTETICO-OBJETIVO-006" + tag + " Cliente Ficticio";
            }
            else
            {
                Text = "TRACE-SINTETICO-AJENA-006 Ficticio";
            }

            FormBorderStyle = overlay ? FormBorderStyle.None : FormBorderStyle.FixedSingle;
            MaximizeBox = false;
            MinimizeBox = !overlay;
            StartPosition = FormStartPosition.Manual;
            if (overlay)
            {
                Bounds = new Rectangle(x, y, width, height);
            }
            else
            {
                ClientSize = new Size(Math.Max(240, width - 16), Math.Max(180, height - 39));
                Location = new Point(x, y);
            }
            TopMost = overlay;
            BackColor = overlay ? OverlayLime : target ? TargetMagenta : OtherBlue;
            DoubleBuffered = true;
            SetStyle(
                ControlStyles.AllPaintingInWmPaint
                    | ControlStyles.UserPaint
                    | ControlStyles.OptimizedDoubleBuffer,
                true);

            if (target)
            {
                Button child = new Button();
                child.Name = "HijoSintetico006";
                child.Text = "HIJO-SINTETICO-006";
                child.FlatStyle = FlatStyle.Flat;
                child.FlatAppearance.BorderColor = Color.White;
                child.FlatAppearance.MouseOverBackColor = ChildPurple;
                child.FlatAppearance.MouseDownBackColor = ChildPurple;
                child.FlatAppearance.CheckedBackColor = ChildPurple;
                child.UseVisualStyleBackColor = false;
                child.BackColor = ChildPurple;
                child.ForeColor = Color.White;
                child.Font = new Font("Segoe UI", 10.0f, FontStyle.Bold);
                child.Location = new Point(70, 210);
                child.Size = new Size(190, 64);
                child.TabStop = false;
                Controls.Add(child);
            }
        }

        protected override void OnPaint(PaintEventArgs e)
        {
            Graphics graphics = e.Graphics;
            Rectangle client = ClientRectangle;

            if (overlay)
            {
                PaintChecker(graphics, client, 16, OverlayLime, OverlayYellow);
                TextRenderer.DrawText(
                    graphics,
                    "SUPERPUESTO-006",
                    Font,
                    client,
                    OverlayDarkRed,
                    TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter);
            }
            else if (target)
            {
                PaintChecker(graphics, client, 24, TargetMagenta, TargetCyan);
                TextRenderer.DrawText(
                    graphics,
                    "OBJETIVO-006",
                    Font,
                    client,
                    Color.White,
                    TextFormatFlags.HorizontalCenter | TextFormatFlags.Top);
            }
            else
            {
                graphics.Clear(OtherBlue);
                TextRenderer.DrawText(
                    graphics,
                    "AJENA-006",
                    Font,
                    client,
                    Color.White,
                    TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter);
            }
        }

        private static void PaintChecker(
            Graphics graphics,
            Rectangle client,
            int cell,
            Color first,
            Color second)
        {
            using (SolidBrush firstBrush = new SolidBrush(first))
            using (SolidBrush secondBrush = new SolidBrush(second))
            {
                for (int y = 0; y < client.Height; y += cell)
                {
                    for (int x = 0; x < client.Width; x += cell)
                    {
                        int width = Math.Min(cell, client.Width - x);
                        int height = Math.Min(cell, client.Height - y);
                        bool even = ((x / cell) + (y / cell)) % 2 == 0;
                        graphics.FillRectangle(
                            even ? firstBrush : secondBrush,
                            client.Left + x,
                            client.Top + y,
                            width,
                            height);
                    }
                }
            }
        }
    }
}
