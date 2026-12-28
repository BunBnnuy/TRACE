using System;
using System.Collections.Generic;
using System.IO;
using System.Text;

namespace TraceJumpRepro
{
    public enum SyntheticMode
    {
        Buggy,
        Fixed
    }

    public enum RequirementControl
    {
        ReviewAddress,
        AcceptTerms,
        AttachReceipt
    }

    /// <summary>
    /// Contrato compartido por la app WinForms, las pruebas offline y el
    /// verificador. Los nombres visibles y los AutomationId de los controles
    /// interactivos son constantes; solo las etiquetas de estado cambian.
    /// </summary>
    public static class ReproContract
    {
        public const string WindowTitle = "TRACE-JUMP-REPRO-SOLICITUD";
        public const string ResultSchema = "trace-jump-repro-result";
        public const int ResultSchemaVersion = 1;
        public const string ModeBuggy = "buggy";
        public const string ModeFixed = "fixed";

        public const string IdReviewAddress = "TraceJump.ReviewAddress";
        public const string IdAcceptTerms = "TraceJump.AcceptTerms";
        public const string IdAttachReceipt = "TraceJump.AttachReceipt";
        public const string IdRecordCheck = "TraceJump.RecordCheck";
        public const string IdConfirm = "TraceJump.Confirm";
        public const string IdClose = "TraceJump.Close";
        public const string IdMode = "TraceJump.Mode";
        public const string IdRequirementsMet = "TraceJump.RequirementsMet";
        public const string IdConfirmState = "TraceJump.ConfirmState";
        public const string IdLastAction = "TraceJump.LastAction";
        public const string IdCheckStatus = "TraceJump.CheckStatus";

        public const string NameReviewAddress = "Revisar direcci\u00f3n";
        public const string NameAcceptTerms = "Aceptar condiciones";
        public const string NameAttachReceipt = "Adjuntar comprobante";
        public const string NameRecordCheck = "Registrar comprobaci\u00f3n";
        public const string NameConfirm = "Confirmar env\u00edo";
        public const string NameClose = "Cerrar ventana";

        public static string[] ExpectedSequence()
        {
            return new string[]
            {
                IdAttachReceipt,
                IdReviewAddress,
                IdAcceptTerms,
                IdRecordCheck
            };
        }

        public static string ModeName(SyntheticMode mode)
        {
            return mode == SyntheticMode.Fixed ? ModeFixed : ModeBuggy;
        }

        public static string RequirementId(RequirementControl control)
        {
            switch (control)
            {
                case RequirementControl.ReviewAddress:
                    return IdReviewAddress;
                case RequirementControl.AcceptTerms:
                    return IdAcceptTerms;
                case RequirementControl.AttachReceipt:
                    return IdAttachReceipt;
                default:
                    throw new ArgumentOutOfRangeException("control");
            }
        }

        public static string RequirementName(RequirementControl control)
        {
            switch (control)
            {
                case RequirementControl.ReviewAddress:
                    return NameReviewAddress;
                case RequirementControl.AcceptTerms:
                    return NameAcceptTerms;
                case RequirementControl.AttachReceipt:
                    return NameAttachReceipt;
                default:
                    throw new ArgumentOutOfRangeException("control");
            }
        }

        /// <summary>
        /// Argumentos admitidos:
        ///   --mode buggy|fixed  (por defecto buggy)
        ///   --result RUTA       (opcional; el archivo solo se escribe al pulsar
        ///                        "Registrar comprobaci\u00f3n")
        /// Tambi\u00e9n se aceptan las formas --mode=VALOR y --result=VALOR.
        /// </summary>
        public static bool TryParseArgs(
            string[] args,
            out SyntheticMode mode,
            out string resultPath,
            out string error)
        {
            mode = SyntheticMode.Buggy;
            resultPath = null;
            error = null;
            bool modeSeen = false;
            bool resultSeen = false;

            if (args == null)
            {
                return true;
            }

            for (int index = 0; index < args.Length; index++)
            {
                string arg = args[index];
                if (arg == "--mode" || arg.StartsWith("--mode=", StringComparison.Ordinal))
                {
                    if (modeSeen)
                    {
                        error = "duplicate_mode";
                        return false;
                    }
                    string value;
                    if (arg == "--mode")
                    {
                        if (index + 1 >= args.Length)
                        {
                            error = "missing_mode_value";
                            return false;
                        }
                        index++;
                        value = args[index];
                    }
                    else
                    {
                        value = arg.Substring("--mode=".Length);
                    }

                    if (string.Equals(value, ModeBuggy, StringComparison.OrdinalIgnoreCase))
                    {
                        mode = SyntheticMode.Buggy;
                    }
                    else if (string.Equals(value, ModeFixed, StringComparison.OrdinalIgnoreCase))
                    {
                        mode = SyntheticMode.Fixed;
                    }
                    else
                    {
                        error = "invalid_mode";
                        return false;
                    }
                    modeSeen = true;
                }
                else if (arg == "--result" || arg.StartsWith("--result=", StringComparison.Ordinal))
                {
                    if (resultSeen)
                    {
                        error = "duplicate_result";
                        return false;
                    }
                    string value;
                    if (arg == "--result")
                    {
                        if (index + 1 >= args.Length)
                        {
                            error = "missing_result_value";
                            return false;
                        }
                        index++;
                        value = args[index];
                    }
                    else
                    {
                        value = arg.Substring("--result=".Length);
                    }

                    if (string.IsNullOrWhiteSpace(value))
                    {
                        error = "empty_result_value";
                        return false;
                    }
                    resultPath = value;
                    resultSeen = true;
                }
                else
                {
                    error = "unknown_argument";
                    return false;
                }
            }

            return true;
        }
    }

    /// <summary>
    /// Estado puro del caso sint\u00e9tico. No usa WinForms, UIA, procesos,
    /// ganchos ni escritorio. En modo Buggy, cambiar "Aceptar condiciones" no
    /// recalcula el bot\u00f3n de confirmaci\u00f3n (defecto intencional); el resto
    /// de cambios s\u00ed lo hace. En modo Fixed cada cambio lo recalcula.
    /// </summary>
    public sealed class ReproState
    {
        private readonly SyntheticMode mode;
        private readonly List<string> clickedControls = new List<string>();
        private bool addressReviewed;
        private bool termsAccepted;
        private bool receiptAttached;
        private bool confirmEnabled;
        private bool confirmed;
        private int confirmCount;

        public ReproState(SyntheticMode mode)
        {
            this.mode = mode;
        }

        public SyntheticMode Mode
        {
            get { return mode; }
        }

        public bool AddressReviewed
        {
            get { return addressReviewed; }
        }

        public bool TermsAccepted
        {
            get { return termsAccepted; }
        }

        public bool ReceiptAttached
        {
            get { return receiptAttached; }
        }

        public bool RequirementsMet
        {
            get { return addressReviewed && termsAccepted && receiptAttached; }
        }

        public bool ConfirmEnabled
        {
            get { return confirmEnabled; }
        }

        public bool Confirmed
        {
            get { return confirmed; }
        }

        public int ConfirmCount
        {
            get { return confirmCount; }
        }

        public string[] ClickedControls
        {
            get { return clickedControls.ToArray(); }
        }

        public void ToggleRequirement(RequirementControl control)
        {
            clickedControls.Add(ReproContract.RequirementId(control));
            switch (control)
            {
                case RequirementControl.ReviewAddress:
                    addressReviewed = !addressReviewed;
                    break;
                case RequirementControl.AcceptTerms:
                    termsAccepted = !termsAccepted;
                    break;
                case RequirementControl.AttachReceipt:
                    receiptAttached = !receiptAttached;
                    break;
                default:
                    throw new ArgumentOutOfRangeException("control");
            }

            RefreshConfirm(control);
        }

        private void RefreshConfirm(RequirementControl trigger)
        {
            if (mode == SyntheticMode.Fixed || trigger != RequirementControl.AcceptTerms)
            {
                confirmEnabled = RequirementsMet;
            }
            // Modo Buggy: el manejador de "Aceptar condiciones" omite esta
            // actualizaci\u00f3n. Si esa casilla es el \u00faltimo requisito en marcarse,
            // "Confirmar env\u00edo" permanece deshabilitado.
        }

        public void MarkRecordCheckClicked()
        {
            clickedControls.Add(ReproContract.IdRecordCheck);
        }

        public bool TryConfirm()
        {
            if (!confirmEnabled || confirmed)
            {
                return false;
            }
            confirmed = true;
            confirmCount += 1;
            clickedControls.Add(ReproContract.IdConfirm);
            return true;
        }

        public string BuildResultJson()
        {
            StringBuilder json = new StringBuilder();
            json.Append("{\n");
            json.Append("  \"schema\": \"").Append(ReproContract.ResultSchema).Append("\",\n");
            json.Append("  \"schema_version\": ").Append(ReproContract.ResultSchemaVersion).Append(",\n");
            json.Append("  \"mode\": \"").Append(ReproContract.ModeName(mode)).Append("\",\n");
            json.Append("  \"window_title\": \"").Append(JsonEscape(ReproContract.WindowTitle)).Append("\",\n");
            json.Append("  \"clicked_controls\": [\n");
            for (int index = 0; index < clickedControls.Count; index++)
            {
                json.Append("    \"").Append(JsonEscape(clickedControls[index])).Append("\"");
                json.Append(index + 1 < clickedControls.Count ? ",\n" : "\n");
            }
            json.Append("  ],\n");
            json.Append("  \"requirements\": {\n");
            json.Append("    \"address_reviewed\": ").Append(BoolJson(addressReviewed)).Append(",\n");
            json.Append("    \"terms_accepted\": ").Append(BoolJson(termsAccepted)).Append(",\n");
            json.Append("    \"receipt_attached\": ").Append(BoolJson(receiptAttached)).Append("\n");
            json.Append("  },\n");
            json.Append("  \"requirements_met\": ").Append(BoolJson(RequirementsMet)).Append(",\n");
            json.Append("  \"confirm_enabled\": ").Append(BoolJson(confirmEnabled)).Append(",\n");
            json.Append("  \"confirmed\": ").Append(BoolJson(confirmed)).Append(",\n");
            json.Append("  \"confirm_count\": ").Append(confirmCount).Append("\n");
            json.Append("}\n");
            return json.ToString();
        }

        public void WriteResultFile(string path)
        {
            if (string.IsNullOrWhiteSpace(path))
            {
                throw new ArgumentException("path");
            }

            string fullPath = Path.GetFullPath(path);
            string parent = Path.GetDirectoryName(fullPath);
            if (!string.IsNullOrEmpty(parent))
            {
                Directory.CreateDirectory(parent);
            }

            string tempPath = fullPath + ".tmp-" + Guid.NewGuid().ToString("N");
            try
            {
                File.WriteAllText(tempPath, BuildResultJson(), new UTF8Encoding(false));
                if (File.Exists(fullPath))
                {
                    File.Delete(fullPath);
                }
                File.Move(tempPath, fullPath);
            }
            finally
            {
                if (File.Exists(tempPath))
                {
                    try
                    {
                        File.Delete(tempPath);
                    }
                    catch
                    {
                    }
                }
            }
        }

        private static string BoolJson(bool value)
        {
            return value ? "true" : "false";
        }

        private static string JsonEscape(string text)
        {
            StringBuilder output = new StringBuilder();
            foreach (char ch in text)
            {
                switch (ch)
                {
                    case '"':
                        output.Append("\\\"");
                        break;
                    case '\\':
                        output.Append("\\\\");
                        break;
                    case '\b':
                        output.Append("\\b");
                        break;
                    case '\f':
                        output.Append("\\f");
                        break;
                    case '\n':
                        output.Append("\\n");
                        break;
                    case '\r':
                        output.Append("\\r");
                        break;
                    case '\t':
                        output.Append("\\t");
                        break;
                    default:
                        if (ch < 0x20)
                        {
                            output.Append("\\u").Append(((int)ch).ToString("x4"));
                        }
                        else
                        {
                            output.Append(ch);
                        }
                        break;
                }
            }
            return output.ToString();
        }
    }
}
