using System;
using System.Drawing;
using System.Windows.Forms;

namespace TraceSynthetic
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
            int height = args.Length > 4 ? int.Parse(args[4]) : 360;

            Application.Run(new SyntheticForm(mode, x, y, width, height));
            return 0;
        }
    }

    internal sealed class SyntheticForm : Form
    {
        private static readonly Color TargetMagenta = Color.FromArgb(255, 0, 170);
        private static readonly Color TargetCyan = Color.FromArgb(0, 170, 255);
        private static readonly Color OverlayLime = Color.FromArgb(0, 255, 0);
        private static readonly Color OverlayYellow = Color.FromArgb(255, 255, 0);

        private readonly bool overlay;

        public SyntheticForm(string mode, int x, int y, int width, int height)
        {
            overlay = string.Equals(mode, "overlay", StringComparison.OrdinalIgnoreCase);
            Text = overlay
                ? "TRACE-SINTETICO-SUPERPUESTO-005 Ficticio"
                : "TRACE-SINTETICO-OBJETIVO-005 Cliente Ficticio";
            FormBorderStyle = overlay ? FormBorderStyle.None : FormBorderStyle.FixedSingle;
            MaximizeBox = false;
            MinimizeBox = true;
            StartPosition = FormStartPosition.Manual;
            Bounds = new Rectangle(x, y, width, height);
            TopMost = overlay;
            BackColor = overlay ? OverlayLime : TargetMagenta;
            DoubleBuffered = true;
            SetStyle(
                ControlStyles.AllPaintingInWmPaint
                    | ControlStyles.UserPaint
                    | ControlStyles.OptimizedDoubleBuffer,
                true);
        }

        protected override void OnPaint(PaintEventArgs e)
        {
            Graphics graphics = e.Graphics;
            Rectangle client = ClientRectangle;
            graphics.Clear(BackColor);

            if (overlay)
            {
                PaintChecker(graphics, client, 16, OverlayLime, OverlayYellow);
                TextRenderer.DrawText(
                    graphics,
                    "SUPERPUESTO-005",
                    Font,
                    client,
                    Color.FromArgb(128, 0, 0),
                    TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter);
            }
            else
            {
                PaintChecker(graphics, client, 24, TargetMagenta, TargetCyan);
                TextRenderer.DrawText(
                    graphics,
                    "OBJETIVO-005",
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
