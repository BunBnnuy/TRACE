using System;
using System.Drawing;
using System.Threading;
using System.Windows.Forms;

namespace TraceUiaSynthetic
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
            int width = args.Length > 3 ? int.Parse(args[3]) : 620;
            int height = args.Length > 4 ? int.Parse(args[4]) : 460;
            string tag = args.Length > 5 ? args[5] : "";

            Application.Run(new SyntheticForm(mode, tag, x, y, width, height));
            return 0;
        }
    }

    internal sealed class SyntheticForm : Form
    {
        private static readonly Color TargetMagenta = Color.FromArgb(255, 0, 170);
        private static readonly Color TargetCyan = Color.FromArgb(0, 170, 255);
        private static readonly Color OtherBlue = Color.FromArgb(72, 120, 176);
        private static readonly Color OverlayLime = Color.FromArgb(0, 255, 0);
        private static readonly Color OverlayYellow = Color.FromArgb(255, 255, 0);
        private static readonly Color OverlayDarkRed = Color.FromArgb(128, 0, 0);
        private const int SlowBlockMs = 1600;

        private readonly bool target;
        private readonly bool overlay;

        public SyntheticForm(string mode, string tag, int x, int y, int width, int height)
        {
            overlay = string.Equals(mode, "overlay", StringComparison.OrdinalIgnoreCase);
            target = string.Equals(mode, "target", StringComparison.OrdinalIgnoreCase);

            MaximizeBox = false;
            StartPosition = FormStartPosition.Manual;
            DoubleBuffered = true;
            SetStyle(
                ControlStyles.AllPaintingInWmPaint
                    | ControlStyles.UserPaint
                    | ControlStyles.OptimizedDoubleBuffer,
                true);

            if (overlay)
            {
                Text = "TRACE-SINTETICO-SUPERPUESTO-007 Ficticio";
                FormBorderStyle = FormBorderStyle.None;
                MinimizeBox = false;
                Bounds = new Rectangle(x, y, width, height);
                TopMost = true;
                BackColor = OverlayLime;
            }
            else if (target)
            {
                Text = "TRACE-SINTETICO-UIA-007" + tag + " Cliente Ficticio";
                FormBorderStyle = FormBorderStyle.FixedSingle;
                MinimizeBox = true;
                ClientSize = new Size(Math.Max(520, width - 16), Math.Max(360, height - 39));
                Location = new Point(x, y);
                BackColor = TargetMagenta;
                BuildTargetControls();
            }
            else
            {
                Text = "TRACE-SINTETICO-AJENA-007" + tag + " Ficticio";
                FormBorderStyle = FormBorderStyle.FixedSingle;
                MinimizeBox = true;
                ClientSize = new Size(Math.Max(360, width - 16), Math.Max(240, height - 39));
                Location = new Point(x, y);
                BackColor = OtherBlue;
                BuildOtherControls();
            }
        }

        private void BuildTargetControls()
        {
            Button save = MakeButton("btnGuardar", "Guardar cambios", 32, 32, 196, 42);
            Button cancel = MakeButton("btnCancelar", "Cancelar operacion", 244, 32, 196, 42);

            TextBox name = new TextBox();
            name.Name = "txtNombre";
            name.AccessibleName = "Campo nombre ficticio";
            name.Text = "Dato ficticio visible";
            name.Location = new Point(32, 102);
            name.Size = new Size(408, 28);
            name.TabIndex = 2;

            TextBox password = new TextBox();
            password.Name = "txtClave";
            password.AccessibleName = "Campo clave ficticio";
            password.Text = "ClaveFicticia-007";
            password.UseSystemPasswordChar = true;
            password.Location = new Point(32, 144);
            password.Size = new Size(408, 28);
            password.TabIndex = 3;

            Button slow = MakeButton("btnLento", "Accion lenta", 32, 204, 196, 42);
            slow.Click += delegate(object sender, EventArgs e)
            {
                Thread.Sleep(SlowBlockMs);
            };

            // Desplaza el formulario durante MouseDown: el hook ya registro el
            // punto de pulsacion con la geometria anterior y la validacion UIA
            // posterior debe degradar de forma determinista a target_changed.
            Button shift = MakeButton("btnDesplazar", "Desplazar objetivo", 244, 204, 196, 42);
            shift.MouseDown += delegate(object sender, MouseEventArgs e)
            {
                this.Left = this.Left + 6;
            };

            Controls.Add(save);
            Controls.Add(cancel);
            Controls.Add(name);
            Controls.Add(password);
            Controls.Add(slow);
            Controls.Add(shift);
        }

        private void BuildOtherControls()
        {
            Button foreign = MakeButton("btnAjeno", "Boton ajeno", 80, 110, 210, 46);
            Controls.Add(foreign);
        }

        private static Button MakeButton(string name, string text, int x, int y, int width, int height)
        {
            Button button = new Button();
            button.Name = name;
            button.Text = text;
            button.Location = new Point(x, y);
            button.Size = new Size(width, height);
            button.UseVisualStyleBackColor = true;
            button.TabStop = false;
            return button;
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
                    "SUPERPUESTO-007",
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
                    "OBJETIVO-007",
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
                    "AJENA-007",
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
