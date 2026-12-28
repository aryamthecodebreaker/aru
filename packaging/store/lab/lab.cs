using System; using System.Diagnostics; using System.IO; using System.Runtime.InteropServices; using System.Windows.Forms; using System.Threading;
class Lab : NativeWindow {
  [DllImport("kernel32.dll", CharSet=CharSet.Unicode)] static extern int RegisterApplicationRestart(string c, int f);
  static string V = VARIANT; static bool quits;
  static void L(string s) { for (int i=0;i<20;i++) try { File.AppendAllText(@"C:\lab\"+V+".log", DateTime.Now.ToString("HH:mm:ss.fff")+" ["+Process.GetCurrentProcess().Id+"] "+s+"\r\n"); return; } catch { Thread.Sleep(20); } }
  protected override void WndProc(ref Message m) {
    if (m.Msg==0x11||m.Msg==0x16||m.Msg==0x10) { L("msg "+m.Msg.ToString("x")+" w="+m.WParam+" l="+m.LParam);
      if (m.Msg==0x16 && m.WParam!=IntPtr.Zero && quits) { L("quitting"); Environment.Exit(0); }
      if (m.Msg==0x11) { m.Result=(IntPtr)1; return; } if (m.Msg==0x16) { m.Result=IntPtr.Zero; return; } }
    base.WndProc(ref m);
  }
  [STAThread] static void Main(string[] a) {
    var exe = Process.GetCurrentProcess().MainModule.FileName;
    if (a.Length>1 && a[0]=="--watchdog") { L("watchdog"); try { Process.GetProcessById(int.Parse(a[1])).WaitForExit(); L("watchdog saw the end"); } catch (Exception e) { L(""+e.Message); } Thread.Sleep(300); return; }
    L("start "+exe+" args="+string.Join(" ",a));
    quits = V.Contains("quit");
    int f = V.Contains("flags0") ? 0 : V.Contains("patch4") ? 4 : 11;
    if (!V.Contains("noreg")) L("register "+f+" -> "+RegisterApplicationRestart("--background", f).ToString("x"));
    if (V.Contains("dog")) Process.Start(new ProcessStartInfo(exe, "--watchdog "+Process.GetCurrentProcess().Id){UseShellExecute=false});
    var w = new Lab(); w.CreateHandle(new CreateParams{Caption="lab "+V, Style = V.Contains("vis") ? 0x10CF0000 : unchecked((int)0x80000000), Width=200, Height=100});
    Application.Run();
  }
}
