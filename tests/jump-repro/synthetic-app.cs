using System;
using System.Drawing;
using System.Windows.Forms;

namespace TraceJumpRepro
{
    internal static class Program
    {
        [STAThread]
        private static int Main(string[] args)
        {
            SyntheticMode mode;
            string resultPath;
            string parseError;
            if (!ReproContract.TryParseArgs(args, out mode, out resultPath, out parseError))
            {
                return 2;
            }

            Application.EnableVisualStyles();
            Application.SetCompatibleTextRenderingDefault(false);
            Application.Run(new ReproForm(new ReproState(mode), resultPath));
            return 0;
        }
    }

    /// <summary>
    /// Aplicaci\u00f3n WinForms sint\u00e9tica. Todos los controles interactivos tienen
    /// AutomationId (Control.Name) y nombre accesible (AccessibleName) fijos.
    /// No instala ganchos, no lee el escritorio ni usa UI Automation.
    /// </summary>
    internal sealed class ReproForm : Form
    {
        private readonly ReproState state;
        private readonly string resultPath;

        private readonly Label modeLabel;
        private readonly Label requirementsLabel;
        private readonly Label confirmStateLabel;
        private readonly Label lastActionLabel;
        private readonly Label checkStatusLabel;
        private readonly CheckBox reviewAddressCheck;
        private readonly CheckBox acceptTermsCheck;
        private readonly CheckBox attachReceiptCheck;
        private readonly Button confirmButton;
        private readonly Button recordCheckButton;
        private readonly Button closeButton;

        private string lastAction = "ninguna";

        public ReproForm(ReproState state, string resultPath)
        {
            this.state = state;
            this.resultPath = resultPath;

            Text = ReproContract.WindowTitle;
            Name = "TraceJump.ReproWindow";
            AccessibleName = ReproContract.WindowTitle;
            AutoScaleMode = AutoScaleMode.Font;
            Font = new Font("Segoe UI", 10.0f, FontStyle.Regular);
            ClientSize = new Size(760, 560);
            FormBorderStyle = FormBorderStyle.FixedSingle;
            MaximizeBox = false;
            MinimizeBox = true;
            StartPosition = FormStartPosition.CenterScreen;
            BackColor = Color.White;
            KeyPreview = false;

            Label heading = new Label();
            heading.Name = "TraceJump.Heading";
            heading.AutoSize = false;
            heading.Location = new Point(28, 20);
            heading.Size = new Size(700, 34);
            heading.Font = new Font("Segoe UI", 16.0f, FontStyle.Bold);
            heading.Text = "TRACE + JUMP \u00b7 Solicitud sint\u00e9tica";
            Controls.Add(heading);

            Label lead = new Label();
            lead.Name = "TraceJump.Lead";
            lead.AutoSize = false;
            lead.Location = new Point(30, 58);
            lead.Size = new Size(700, 26);
            lead.Text = "Marca los tres requisitos y registra la comprobaci\u00f3n.";
            Controls.Add(lead);

            modeLabel = NewStatusLabel(ReproContract.IdMode, new Point(30, 94), new Size(700, 26));
            modeLabel.Font = new Font("Segoe UI", 10.0f, FontStyle.Bold);
            Controls.Add(modeLabel);

            Label requirementsHeading = new Label();
            requirementsHeading.Name = "TraceJump.RequirementsHeading";
            requirementsHeading.AutoSize = false;
            requirementsHeading.Location = new Point(30, 138);
            requirementsHeading.Size = new Size(700, 24);
            requirementsHeading.Font = new Font("Segoe UI", 10.0f, FontStyle.Bold);
            requirementsHeading.Text = "Requisitos de la solicitud";
            Controls.Add(requirementsHeading);

            reviewAddressCheck = NewRequirementCheck(
                ReproContract.IdReviewAddress,
                ReproContract.NameReviewAddress,
                RequirementControl.ReviewAddress,
                new Point(48, 172));
            Controls.Add(reviewAddressCheck);

            acceptTermsCheck = NewRequirementCheck(
                ReproContract.IdAcceptTerms,
                ReproContract.NameAcceptTerms,
                RequirementControl.AcceptTerms,
                new Point(48, 210));
            Controls.Add(acceptTermsCheck);

            attachReceiptCheck = NewRequirementCheck(
                ReproContract.IdAttachReceipt,
                ReproContract.NameAttachReceipt,
                RequirementControl.AttachReceipt,
                new Point(48, 248));
            Controls.Add(attachReceiptCheck);

            requirementsLabel = NewStatusLabel(ReproContract.IdRequirementsMet, new Point(48, 292), new Size(650, 24));
            Controls.Add(requirementsLabel);

            confirmStateLabel = NewStatusLabel(ReproContract.IdConfirmState, new Point(48, 322), new Size(650, 24));
            confirmStateLabel.Font = new Font("Segoe UI", 10.0f, FontStyle.Bold);
            Controls.Add(confirmStateLabel);

            confirmButton = new Button();
            confirmButton.Name = ReproContract.IdConfirm;
            confirmButton.AccessibleName = ReproContract.NameConfirm;
            confirmButton.Text = ReproContract.NameConfirm;
            confirmButton.Location = new Point(40, 364);
            confirmButton.Size = new Size(210, 44);
            confirmButton.Click += OnConfirmClick;
            Controls.Add(confirmButton);

            recordCheckButton = new Button();
            recordCheckButton.Name = ReproContract.IdRecordCheck;
            recordCheckButton.AccessibleName = ReproContract.NameRecordCheck;
            recordCheckButton.Text = ReproContract.NameRecordCheck;
            recordCheckButton.Location = new Point(268, 364);
            recordCheckButton.Size = new Size(230, 44);
            recordCheckButton.Click += OnRecordCheckClick;
            Controls.Add(recordCheckButton);

            closeButton = new Button();
            closeButton.Name = ReproContract.IdClose;
            closeButton.AccessibleName = ReproContract.NameClose;
            closeButton.Text = ReproContract.NameClose;
            closeButton.Location = new Point(516, 364);
            closeButton.Size = new Size(196, 44);
            closeButton.Click += OnCloseClick;
            Controls.Add(closeButton);

            GroupBox outputGroup = new GroupBox();
            outputGroup.Name = "TraceJump.OutputGroup";
            outputGroup.Text = "Resultado objetivo";
            outputGroup.Location = new Point(28, 426);
            outputGroup.Size = new Size(704, 112);
            Controls.Add(outputGroup);

            lastActionLabel = NewStatusLabel(ReproContract.IdLastAction, new Point(16, 26), new Size(670, 22));
            outputGroup.Controls.Add(lastActionLabel);

            checkStatusLabel = NewStatusLabel(ReproContract.IdCheckStatus, new Point(16, 50), new Size(670, 22));
            outputGroup.Controls.Add(checkStatusLabel);

            Label privacyNote = new Label();
            privacyNote.Name = "TraceJump.PrivacyNote";
            privacyNote.AutoSize = false;
            privacyNote.Location = new Point(16, 76);
            privacyNote.Size = new Size(670, 24);
            privacyNote.ForeColor = Color.DimGray;
            privacyNote.Text = "Solo datos sint\u00e9ticos locales; sin red, sin texto introducido.";
            outputGroup.Controls.Add(privacyNote);

            SyncView();
        }

        private CheckBox NewRequirementCheck(
            string automationId,
            string accessibleName,
            RequirementControl control,
            Point location)
        {
            CheckBox check = new CheckBox();
            check.Name = automationId;
            check.AccessibleName = accessibleName;
            check.Text = accessibleName;
            check.AutoSize = false;
            check.Location = location;
            check.Size = new Size(430, 30);
            check.Tag = control;
            check.Click += OnRequirementClick;
            return check;
        }

        private static Label NewStatusLabel(string automationId, Point location, Size size)
        {
            Label label = new Label();
            label.Name = automationId;
            label.AutoSize = false;
            label.Location = location;
            label.Size = size;
            return label;
        }

        private void OnRequirementClick(object sender, EventArgs e)
        {
            CheckBox check = (CheckBox)sender;
            RequirementControl control = (RequirementControl)check.Tag;
            state.ToggleRequirement(control);
            lastAction = "clic en " + ReproContract.RequirementName(control);
            SyncView();
        }

        private void OnConfirmClick(object sender, EventArgs e)
        {
            bool accepted = state.TryConfirm();
            lastAction = accepted
                ? "confirmaci\u00f3n aceptada"
                : "confirmaci\u00f3n rechazada";
            SyncView();
        }

        private void OnRecordCheckClick(object sender, EventArgs e)
        {
            state.MarkRecordCheckClicked();
            lastAction = "clic en " + ReproContract.NameRecordCheck;

            if (string.IsNullOrEmpty(resultPath))
            {
                checkStatusLabel.Text = "Comprobaci\u00f3n registrada en pantalla (sin archivo de resultado).";
            }
            else
            {
                try
                {
                    state.WriteResultFile(resultPath);
                    checkStatusLabel.Text = "Comprobaci\u00f3n registrada en el archivo de resultado.";
                }
                catch (Exception error)
                {
                    checkStatusLabel.Text = "Error al registrar la comprobaci\u00f3n (" + error.GetType().Name + ").";
                }
            }
            SyncView();
        }

        private void OnCloseClick(object sender, EventArgs e)
        {
            Close();
        }

        private void SyncView()
        {
            modeLabel.Text = "Modo: " + (state.Mode == SyntheticMode.Fixed
                ? "CORREGIDO"
                : "DEFECTO (bug intencional)");

            reviewAddressCheck.Checked = state.AddressReviewed;
            acceptTermsCheck.Checked = state.TermsAccepted;
            attachReceiptCheck.Checked = state.ReceiptAttached;

            requirementsLabel.Text = "Requisitos completos: " + (state.RequirementsMet ? "s\u00ed" : "no");
            confirmStateLabel.Text = "Confirmar env\u00edo: " + (state.Confirmed
                ? "CONFIRMADO"
                : state.ConfirmEnabled ? "HABILITADO" : "DESHABILITADO");

            confirmButton.Enabled = state.ConfirmEnabled && !state.Confirmed;
            lastActionLabel.Text = "\u00daltima acci\u00f3n: " + lastAction;
        }
    }
}
