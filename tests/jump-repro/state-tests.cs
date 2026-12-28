using System;
using System.IO;

namespace TraceJumpRepro
{
    /// <summary>
    /// Pruebas offline del estado sint\u00e9tico. No carga WinForms, no crea
    /// ventanas, no usa UIA ni ganchos y no toca el escritorio.
    /// </summary>
    internal static class SelfTests
    {
        private static int passed;
        private static int failed;

        private static void Check(bool condition, string name, string detail)
        {
            if (condition)
            {
                passed++;
                Console.WriteLine("[PASS] " + name);
            }
            else
            {
                failed++;
                string suffix = string.IsNullOrEmpty(detail) ? "" : " :: " + detail;
                Console.WriteLine("[FAIL] " + name + suffix);
            }
        }

        private static void Check(bool condition, string name)
        {
            Check(condition, name, "");
        }

        private static ReproState StateAfterTargetToggles(SyntheticMode mode)
        {
            ReproState state = new ReproState(mode);
            state.ToggleRequirement(RequirementControl.AttachReceipt);
            state.ToggleRequirement(RequirementControl.ReviewAddress);
            state.ToggleRequirement(RequirementControl.AcceptTerms);
            return state;
        }

        private static string Join(string[] values)
        {
            return string.Join(",", values);
        }

        private static void TestContract()
        {
            Check(ReproContract.WindowTitle == "TRACE-JUMP-REPRO-SOLICITUD", "titulo de ventana estable");
            Check(ReproContract.NameReviewAddress == "Revisar direcci\u00f3n", "nombre accesible Revisar direccion");
            Check(ReproContract.NameAcceptTerms == "Aceptar condiciones", "nombre accesible Aceptar condiciones");
            Check(ReproContract.NameAttachReceipt == "Adjuntar comprobante", "nombre accesible Adjuntar comprobante");
            Check(ReproContract.NameRecordCheck == "Registrar comprobaci\u00f3n", "nombre accesible Registrar comprobacion");
            Check(ReproContract.NameConfirm == "Confirmar env\u00edo", "nombre accesible Confirmar envio");
            Check(ReproContract.RequirementId(RequirementControl.ReviewAddress) == "TraceJump.ReviewAddress", "AutomationId ReviewAddress");
            Check(ReproContract.RequirementId(RequirementControl.AcceptTerms) == "TraceJump.AcceptTerms", "AutomationId AcceptTerms");
            Check(ReproContract.RequirementId(RequirementControl.AttachReceipt) == "TraceJump.AttachReceipt", "AutomationId AttachReceipt");
            Check(ReproContract.ExpectedSequence().Length == 4, "secuencia esperada de cuatro clics");
            Check(
                Join(ReproContract.ExpectedSequence()) == "TraceJump.AttachReceipt,TraceJump.ReviewAddress,TraceJump.AcceptTerms,TraceJump.RecordCheck",
                "orden exacto de la secuencia esperada");
        }

        private static void TestArgParser()
        {
            SyntheticMode mode;
            string resultPath;
            string error;

            Check(ReproContract.TryParseArgs(new string[0], out mode, out resultPath, out error), "parser: sin argumentos");
            Check(mode == SyntheticMode.Buggy && resultPath == null, "parser: modo por defecto buggy");

            Check(ReproContract.TryParseArgs(new string[] { "--mode", "fixed", "--result", "C:\\tmp\\r.json" }, out mode, out resultPath, out error), "parser: modo fixed y result");
            Check(mode == SyntheticMode.Fixed && resultPath == "C:\\tmp\\r.json", "parser: valores leidos");

            Check(ReproContract.TryParseArgs(new string[] { "--mode=buggy", "--result=C:\\tmp\\r2.json" }, out mode, out resultPath, out error), "parser: formas con igual");
            Check(mode == SyntheticMode.Buggy && resultPath == "C:\\tmp\\r2.json", "parser: valores con igual");

            Check(!ReproContract.TryParseArgs(new string[] { "--mode", "other" }, out mode, out resultPath, out error), "parser: rechaza modo invalido");
            Check(!ReproContract.TryParseArgs(new string[] { "--unknown" }, out mode, out resultPath, out error), "parser: rechaza argumento desconocido");
            Check(!ReproContract.TryParseArgs(new string[] { "--result" }, out mode, out resultPath, out error), "parser: rechaza result sin valor");
            Check(!ReproContract.TryParseArgs(new string[] { "--mode", "fixed", "--mode", "buggy" }, out mode, out resultPath, out error), "parser: rechaza mode duplicado");
        }

        private static void TestTargetSequenceBuggy()
        {
            ReproState state = new ReproState(SyntheticMode.Buggy);
            Check(!state.ConfirmEnabled && !state.RequirementsMet, "buggy: estado inicial deshabilitado");
            Check(!state.TryConfirm(), "buggy: no confirma antes de habilitar");

            state.ToggleRequirement(RequirementControl.AttachReceipt);
            Check(state.ReceiptAttached && !state.RequirementsMet && !state.ConfirmEnabled, "buggy: tras Adjuntar comprobante sigue deshabilitado");

            state.ToggleRequirement(RequirementControl.ReviewAddress);
            Check(state.ReceiptAttached && state.AddressReviewed && !state.RequirementsMet && !state.ConfirmEnabled, "buggy: tras Revisar direccion sigue deshabilitado");

            state.ToggleRequirement(RequirementControl.AcceptTerms);
            Check(state.RequirementsMet, "buggy: los tres requisitos quedan marcados");
            Check(!state.ConfirmEnabled, "buggy: Confirmar envio sigue deshabilitado con los tres requisitos");
            Check(!state.TryConfirm(), "buggy: no acepta confirmacion con el boton deshabilitado");
            Check(state.ConfirmCount == 0 && !state.Confirmed, "buggy: contador de confirmacion permanece en cero");

            state.MarkRecordCheckClicked();
            string sequence = Join(state.ClickedControls);
            Check(
                sequence == "TraceJump.AttachReceipt,TraceJump.ReviewAddress,TraceJump.AcceptTerms,TraceJump.RecordCheck",
                "buggy: secuencia de clics registrada exacta",
                sequence);
            Check(state.ClickedControls.Length == 4, "buggy: cuatro clics registrados");

            string json = state.BuildResultJson();
            Check(json.Contains("\"mode\": \"buggy\""), "buggy: JSON declara mode buggy");
            Check(json.Contains("\"requirements_met\": true"), "buggy: JSON declara requisitos completos");
            Check(json.Contains("\"confirm_enabled\": false"), "buggy: JSON declara confirm deshabilitado");
            Check(json.Contains("\"confirmed\": false"), "buggy: JSON declara confirmed false");
            Check(json.Contains("\"confirm_count\": 0"), "buggy: JSON declara confirm_count 0");
        }

        private static void TestTargetSequenceFixed()
        {
            ReproState state = StateAfterTargetToggles(SyntheticMode.Fixed);
            Check(state.RequirementsMet, "fixed: los tres requisitos quedan marcados");
            Check(state.ConfirmEnabled, "fixed: Confirmar envio queda habilitado con los tres requisitos");

            state.MarkRecordCheckClicked();
            string sequence = Join(state.ClickedControls);
            Check(
                sequence == "TraceJump.AttachReceipt,TraceJump.ReviewAddress,TraceJump.AcceptTerms,TraceJump.RecordCheck",
                "fixed: secuencia de clics registrada exacta",
                sequence);
            string json = state.BuildResultJson();
            Check(json.Contains("\"mode\": \"fixed\""), "fixed: JSON declara mode fixed");
            Check(json.Contains("\"requirements_met\": true"), "fixed: JSON declara requisitos completos");
            Check(json.Contains("\"confirm_enabled\": true"), "fixed: JSON declara confirm habilitado");
            Check(json.Contains("\"confirmed\": false"), "fixed: JSON declara confirmed false antes de confirmar");

            Check(state.TryConfirm(), "fixed: confirmacion aceptada cuando el boton esta habilitado");
            Check(state.Confirmed && state.ConfirmCount == 1, "fixed: confirmacion registrada una vez");
            Check(!state.TryConfirm() && state.ConfirmCount == 1, "fixed: segunda confirmacion rechazada");
        }

        private static void TestOrderDependenceAndFixedPermutations()
        {
            ReproState buggy = new ReproState(SyntheticMode.Buggy);
            buggy.ToggleRequirement(RequirementControl.AcceptTerms);
            buggy.ToggleRequirement(RequirementControl.AttachReceipt);
            buggy.ToggleRequirement(RequirementControl.ReviewAddress);
            Check(buggy.RequirementsMet && buggy.ConfirmEnabled, "buggy: otro orden que termina en Revisar direccion si habilita");
            buggy.ToggleRequirement(RequirementControl.AcceptTerms);
            Check(!buggy.RequirementsMet && buggy.ConfirmEnabled, "buggy: desmarcar Aceptar condiciones deja el boton obsoleto habilitado");

            RequirementControl[][] permutations = new RequirementControl[][]
            {
                new RequirementControl[] { RequirementControl.ReviewAddress, RequirementControl.AcceptTerms, RequirementControl.AttachReceipt },
                new RequirementControl[] { RequirementControl.ReviewAddress, RequirementControl.AttachReceipt, RequirementControl.AcceptTerms },
                new RequirementControl[] { RequirementControl.AcceptTerms, RequirementControl.ReviewAddress, RequirementControl.AttachReceipt },
                new RequirementControl[] { RequirementControl.AcceptTerms, RequirementControl.AttachReceipt, RequirementControl.ReviewAddress },
                new RequirementControl[] { RequirementControl.AttachReceipt, RequirementControl.ReviewAddress, RequirementControl.AcceptTerms },
                new RequirementControl[] { RequirementControl.AttachReceipt, RequirementControl.AcceptTerms, RequirementControl.ReviewAddress }
            };

            bool allFixedConsistent = true;
            for (int index = 0; index < permutations.Length; index++)
            {
                ReproState state = new ReproState(SyntheticMode.Fixed);
                for (int step = 0; step < permutations[index].Length; step++)
                {
                    state.ToggleRequirement(permutations[index][step]);
                    if (state.ConfirmEnabled != state.RequirementsMet)
                    {
                        allFixedConsistent = false;
                    }
                }
                for (int step = 0; step < permutations[index].Length; step++)
                {
                    state.ToggleRequirement(permutations[index][step]);
                    if (state.ConfirmEnabled != state.RequirementsMet)
                    {
                        allFixedConsistent = false;
                    }
                }
                if (state.RequirementsMet || state.ConfirmEnabled)
                {
                    allFixedConsistent = false;
                }
            }
            Check(allFixedConsistent, "fixed: boton coherente en las seis permutaciones al marcar y desmarcar");
            Check(permutations.Length == 6, "fixed: cobertura de seis permutaciones");
        }

        private static void TestFileWrite()
        {
            string root = Path.Combine(Path.GetTempPath(), "trace-jump-repro-state-" + Guid.NewGuid().ToString("N"));
            Directory.CreateDirectory(root);
            try
            {
                string path = Path.Combine(root, "nested", "result.json");
                ReproState first = StateAfterTargetToggles(SyntheticMode.Buggy);
                first.MarkRecordCheckClicked();
                first.WriteResultFile(path);
                string content = File.ReadAllText(path, System.Text.Encoding.UTF8);
                Check(File.Exists(path), "archivo: resultado escrito en ruta nueva");
                Check(content == first.BuildResultJson(), "archivo: contenido identico al JSON canonico");
                Check(content.EndsWith("\n", StringComparison.Ordinal), "archivo: termina con salto de linea");

                ReproState second = StateAfterTargetToggles(SyntheticMode.Buggy);
                second.MarkRecordCheckClicked();
                second.WriteResultFile(path);
                Check(File.ReadAllText(path, System.Text.Encoding.UTF8) == content, "archivo: reescritura determinista");
                Check(Directory.GetFiles(Path.GetDirectoryName(path), "*.tmp-*").Length == 0, "archivo: sin temporales residuales");
            }
            finally
            {
                try
                {
                    Directory.Delete(root, true);
                }
                catch
                {
                }
            }
        }

        private static int Emit(string[] args)
        {
            if (args.Length != 3)
            {
                return 2;
            }
            SyntheticMode mode;
            if (string.Equals(args[1], ReproContract.ModeBuggy, StringComparison.Ordinal))
            {
                mode = SyntheticMode.Buggy;
            }
            else if (string.Equals(args[1], ReproContract.ModeFixed, StringComparison.Ordinal))
            {
                mode = SyntheticMode.Fixed;
            }
            else
            {
                return 2;
            }

            ReproState state = StateAfterTargetToggles(mode);
            state.MarkRecordCheckClicked();
            state.WriteResultFile(args[2]);
            return 0;
        }

        private static int RunAll()
        {
            passed = 0;
            failed = 0;
            TestContract();
            TestArgParser();
            TestTargetSequenceBuggy();
            TestTargetSequenceFixed();
            TestOrderDependenceAndFixedPermutations();
            TestFileWrite();
            Console.WriteLine("[RESULT] state tests: " + passed + " superadas, " + failed + " fallidas");
            return failed == 0 ? 0 : 1;
        }

        private static int Main(string[] args)
        {
            if (args.Length > 0 && args[0] == "--emit")
            {
                return Emit(args);
            }
            return RunAll();
        }
    }
}
