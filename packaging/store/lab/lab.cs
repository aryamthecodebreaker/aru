using System; using System.Diagnostics; using System.IO; using System.Runtime.InteropServices; using System.Text; using System.Windows.Forms; using System.Threading;
class Lab : NativeWindow {
  [DllImport("kernel32.dll", CharSet=CharSet.Unicode)] static extern int RegisterApplicationRestart(string c, int f);
  [DllImport("kernel32.dll", CharSet=CharSet.Unicode)] static extern int GetCurrentPackageFullName(ref int n, StringBuilder s);
  [DllImport("kernel32.dll", SetLastError=true)] static extern bool InitializeProcThreadAttributeList(IntPtr l, int c, int f, ref IntPtr s);
  [DllImport("kernel32.dll", SetLastError=true)] static extern bool UpdateProcThreadAttribute(IntPtr l, uint f, IntPtr a, ref int v, IntPtr s, IntPtr p, IntPtr r);
  [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)] struct SI { public int cb; public string r, d, t; public int x,y,xs,ys,xc,yc,fa,fl; public short sw, cr; public IntPtr r2, i, o, e, attrs; }
  [StructLayout(LayoutKind.Sequential)] struct PI { public IntPtr p, t; public int pid, tid; }
  [DllImport("kernel32.dll", CharSet=CharSet.Unicode, SetLastError=true)] static extern bool CreateProcess(string a, StringBuilder c, IntPtr pa, IntPtr ta, bool inh, int f, IntPtr env, string dir, ref SI si, out PI pi);
  static string V = VARIANT; static int VER = VERSION; static bool quits;
  static string Id() { int n=512; var s=new StringBuilder(n); int e=GetCurrentPackageFullName(ref n,s); return e==0?s.ToString():"none("+e+")"; }
  static void L(string s) { for (int i=0;i<20;i++) try { File.AppendAllText(@"C:\lab\"+V+".log", DateTime.Now.ToString("HH:mm:ss.fff")+" ["+Process.GetCurrentProcess().Id+"] "+s+"\r\n"); return; } catch { Thread.Sleep(20); } }
  protected override void WndProc(ref Message m) {
    if (m.Msg==0x11||m.Msg==0x16||m.Msg==0x10) { L("msg "+m.Msg.ToString("x")+" w="+m.WParam+" l="+m.LParam);
      if (m.Msg==0x16 && m.WParam!=IntPtr.Zero && quits) { L("quitting"); Environment.Exit(0); }
      if (m.Msg==0x11) { m.Result=(IntPtr)1; return; } if (m.Msg==0x16) { m.Result=IntPtr.Zero; return; } }
    base.WndProc(ref m);
  }
  static void Outside(string exe, string args) {
    IntPtr size=IntPtr.Zero; InitializeProcThreadAttributeList(IntPtr.Zero,1,0,ref size); var l=Marshal.AllocHGlobal(size);
    bool a=InitializeProcThreadAttributeList(l,1,0,ref size); int pol=4; bool b=UpdateProcThreadAttribute(l,0,(IntPtr)0x20012,ref pol,(IntPtr)4,IntPtr.Zero,IntPtr.Zero);
    var si=new SI(); si.cb=Marshal.SizeOf(typeof(SI)); si.attrs=l; PI pi;
    bool c=CreateProcess(null,new StringBuilder("\""+exe+"\" "+args),IntPtr.Zero,IntPtr.Zero,false,0x80000,IntPtr.Zero,null,ref si,out pi); L("outside "+a+b+c+" err="+(c?0:Marshal.GetLastWin32Error())+" pid="+pi.pid);
  }
  static void SelfUpdate() {
    Thread.Sleep(70000);
    try { L("updating myself"); var pm=new Windows.Management.Deployment.PackageManager();
      var op=pm.AddPackageAsync(new Uri(@"C:\lab\"+V+"-1.0.2.0.msix"), null, Windows.Management.Deployment.DeploymentOptions.ForceTargetApplicationShutdown);
      while (op.Status==Windows.Foundation.AsyncStatus.Started) Thread.Sleep(50); L("status "+op.Status+" "+op.ErrorCode); } catch (Exception e) { L(""+e); }
  }
  [STAThread] static void Main(string[] a) {
    var exe = Process.GetCurrentProcess().MainModule.FileName;
    if (a.Length>1 && a[0]=="--watchdog") {
      L("watchdog id="+Id()); try { Process.GetProcessById(int.Parse(a[1])).WaitForExit(); } catch (Exception e) { L(""+e.Message); } L("watchdog saw the end");
      var alias=Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData)+@"\Microsoft\WindowsApps\lab-"+V+".exe";
      for (int i=0;i<40;i++) { try { var p=Process.Start(new ProcessStartInfo(alias,"--background"){UseShellExecute=false}); L("alias try "+i+" pid "+p.Id); if (p.WaitForExit(3000)) L(" it ended with "+p.ExitCode); else { L(" it lives"); return; } } catch (Exception e) { L("alias try "+i+" "+e.Message); } Thread.Sleep(500); }
      return; }
    L("start "+exe+" args="+string.Join(" ",a)+" id="+Id());
    quits = V.Contains("quit");
    if (!V.Contains("noreg")) L("register -> "+RegisterApplicationRestart("--background", 11).ToString("x"));
    if (V.Contains("outside")) Outside(exe, "--watchdog "+Process.GetCurrentProcess().Id);
    if (V.Contains("inside")) Process.Start(new ProcessStartInfo(exe, "--watchdog "+Process.GetCurrentProcess().Id){UseShellExecute=false});
    if (V.Contains("self") && VER==1) new Thread(SelfUpdate){IsBackground=true}.Start();
    var w = new Lab(); w.CreateHandle(new CreateParams{Caption="lab "+V, Style = unchecked((int)0x80000000), Width=200, Height=100});
    Application.Run();
  }
}
