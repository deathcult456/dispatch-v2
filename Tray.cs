using System;
using System.IO;
using System.Text;
using System.Linq;
using System.Drawing;
using System.Windows.Forms;
using System.Diagnostics;
using System.Net;
using System.Threading;
using Microsoft.Win32;

sealed class DispatchTray : Form {
    const string RunKey=@"Software\Microsoft\Windows\CurrentVersion\Run", Settings=@"HKEY_CURRENT_USER\Software\DispatchV2";
    const string Signal=@"Local\DispatchV2.Settings";
    static string Engine=Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"dispatchv2.exe");
    static string Command { get {return "\""+Application.ExecutablePath+"\" --login";} }
    static void Auto(bool enable) {
        using(var key=Registry.CurrentUser.CreateSubKey(RunKey)){
            var old=key.GetValue("DispatchV2") as string;
            if(old!=null && old!=Command)throw new IOException("Une autre installation utilise déjà cette entrée de démarrage.");
            if(enable)key.SetValue("DispatchV2",Command);
            else key.DeleteValue("DispatchV2",false);
        }
    }
    static bool AutoOn(){return (string)Registry.GetValue(@"HKEY_CURRENT_USER\"+RunKey,"DispatchV2","")==Command;}
    static void Error(Exception e){MessageBox.Show(e.Message,"Dispatch V2",MessageBoxButtons.OK,MessageBoxIcon.Error);}
    [STAThread] static int Main(string[] args){
        try {
            if(!File.Exists(Engine)) throw new IOException("Moteur dispatchv2.exe introuvable.");
            bool install=args.Contains("--install");
            if(install)Auto(true);
            bool first;
            using(var signal=new EventWaitHandle(false,EventResetMode.AutoReset,Signal,out first)){
                if(!first){if(!args.Contains("--login")) signal.Set();return 0;}
                Application.EnableVisualStyles();
                Application.SetCompatibleTextRenderingDefault(false);
                using(var window=new DispatchTray()){
                    var handle=window.Handle;
                    var listener=ThreadPool.RegisterWaitForSingleObject(signal,(state,expired)=>window.Post(window.OpenSettings),null,-1,false);
                    try { window.StartProxy();Application.Run(); }
                    finally {listener.Unregister(null);window.StopProxy();window.tray.Visible=false;window.tray.Dispose();}
                }
            }
            return 0;
        }catch(Exception e){Error(e);return 1;}
    }
    [System.Runtime.InteropServices.DllImport("user32.dll")] static extern bool DestroyIcon(IntPtr h);
    static Icon Badge(bool on){
        using(var image=new Bitmap(32,32))
        using(var g=Graphics.FromImage(image))
        using(var b=new SolidBrush(on?Color.FromArgb(0,132,110):Color.FromArgb(82,96,118))){
            g.SmoothingMode=System.Drawing.Drawing2D.SmoothingMode.AntiAlias;
            g.FillEllipse(b,1,1,30,30);
            if(on){
                var arrow=new[]{new Point(7,9),new Point(18,9),new Point(18,6),new Point(25,11),new Point(18,16),new Point(18,13),new Point(7,13)};
                g.FillPolygon(Brushes.White,arrow);
                g.FillPolygon(Brushes.White,arrow.Select(p=>new Point(32-p.X,32-p.Y)).ToArray());
            }else g.FillRectangle(Brushes.White,10,10,12,12);
            var h=image.GetHicon();
            try{using(var view=Icon.FromHandle(h))return (Icon)view.Clone();}finally{DestroyIcon(h);}
        }
    }
    static readonly Icon Running=Badge(true),Idle=Badge(false);
    NotifyIcon tray=new NotifyIcon();
    ToolStripMenuItem state=new ToolStripMenuItem(),toggle=new ToolStripMenuItem(),startup=new ToolStripMenuItem();
    Label indicator=new Label();
    TextBox host=new TextBox();
    NumericUpDown port=new NumericUpDown{Minimum=1,Maximum=65535};
    CheckedListBox list=new CheckedListBox{CheckOnClick=true,IntegralHeight=false,HorizontalScrollbar=true};
    Button power=new Button();
    Process engine;
    string ip="127.0.0.1";
    int number=1080;
    string[] ids=new string[0];
    bool initial=true;
    string Endpoint {get{return new IPEndPoint(IPAddress.Parse(ip),number).ToString();}}
    class Card {
        public string Id,Name; public bool Up;
        public override string ToString(){return Name+(Up?"    •    Connectée":"    •    Déconnectée");}
    }
    void Post(Action job){try {BeginInvoke(job);}catch(InvalidOperationException){}}
    static ProcessStartInfo Info(string args){
        return new ProcessStartInfo(Engine,args){UseShellExecute=false,CreateNoWindow=true,RedirectStandardOutput=true,StandardOutputEncoding=Encoding.UTF8};
    }
    Card[] Cards(){
        using(var p=Process.Start(Info("--cards"))){
            var lines=p.StandardOutput.ReadToEnd().Split(new[]{'\r','\n'},StringSplitOptions.RemoveEmptyEntries);
            p.WaitForExit();
            if(p.ExitCode!=0) throw new IOException("Lecture des cartes Ethernet impossible.");
            return lines.Select(x=>x.Split('\t')).Select(f=>new Card{Id=f[0],Up=f[1]=="1",Name=f[2]}).ToArray();
        }
    }
    void Save(){Registry.SetValue(Settings,"Proxy",ip+"|"+number+"|"+String.Join(",",ids));}
    void LoadConfig(){
        string saved=Registry.GetValue(Settings,"Proxy","") as string;
        if(!String.IsNullOrEmpty(saved)){
            var f=saved.Split('|');
            IPAddress a;int n;
            if(f.Length==3 && IPAddress.TryParse(f[0],out a) && IPAddress.IsLoopback(a) && Int32.TryParse(f[1],out n) && n>0 && n<=65535){
                ip=a.ToString();number=n;
                ids=f[2].Split(',').Where(x=>x.Length==32 && x.All(Uri.IsHexDigit)).ToArray();
                initial=ids.Length==0;
            }
        }
    }
    void Status(string text,bool ok){
        state.Text=text+"   ·   "+Endpoint;
        indicator.Text=state.Text;
        indicator.ForeColor=ok?Color.Teal:Color.DarkSlateGray;
        var tip="Dispatch V2 · "+state.Text;tray.Text=tip.Substring(0,Math.Min(63,tip.Length));
        tray.Icon=ok?Running:Idle;Icon=tray.Icon;
        power.Text=toggle.Text=engine==null?"Démarrer":"Arrêter";
    }
    void StartProxy(){
        if(engine!=null)return;
        try{
            if(initial){
                var cards=Cards();
                ids=cards.Where(c=>c.Name=="Ethernet" || c.Name=="Ethernet 13").Select(c=>c.Id).ToArray();
                if(ids.Length==0)ids=cards.Where(c=>c.Up).Select(c=>c.Id).ToArray();
                if(ids.Length==0){Status("Aucune carte choisie",false);return;}
                initial=false;Save();
            }
            var info=Info(Endpoint+" "+String.Join(" ",ids));
            info.RedirectStandardInput=true;
            var p=new Process{StartInfo=info};
            string problem=null;
            p.OutputDataReceived+=(s,e)=>Post(delegate{
                if(engine!=p)return;
                if(e.Data==null){
                    engine=null;p.Dispose();Status("À l’arrêt",false);
                    tray.ShowBalloonTip(5000,"Dispatch V2",problem??"Le moteur s’est arrêté.",ToolTipIcon.Warning);
                    indicator.Text=problem??"Le moteur s’est arrêté.";
                } else if(e.Data.StartsWith("READY ")){
                    int count=Int32.Parse(e.Data.Substring(6));
                    Status(count==0?"En attente du réseau":"En marche · "+count+"/"+ids.Length+" carte(s)",count>0);
                } else if(e.Data.StartsWith("ERROR "))problem=e.Data.Substring(6);
            });
            p.Start();engine=p;Status("Démarrage…",false);p.BeginOutputReadLine();
        }catch(Exception e){StopProxy();Status("Erreur au démarrage",false);tray.ShowBalloonTip(5000,"Dispatch V2",e.Message,ToolTipIcon.Error);}
    }
    void StopProxy(){
        var p=engine;engine=null;
        if(p!=null){
            try{p.StandardInput.Close();if(!p.WaitForExit(1500)){p.Kill();p.WaitForExit(1000);}}
            catch(InvalidOperationException){}finally{p.Dispose();}
        }
        Status("À l’arrêt",false);
    }
    void Toggle(){if(engine==null)StartProxy();else StopProxy();}
    void OpenSettings(){
        if(!Visible){
            try{
                host.Text=ip;port.Value=number;
                var cards=Cards();list.Items.Clear();
                foreach(var c in cards)list.Items.Add(c,ids.Contains(c.Id));
                Show();
            }catch(Exception e){Error(e);return;}
        }
        WindowState=FormWindowState.Normal;Activate();
    }
    void Apply(){
        try{
            IPAddress address;
            if(!IPAddress.TryParse(host.Text.Trim(),out address)||!IPAddress.IsLoopback(address))
                throw new IOException("Utilisez une adresse locale comme 127.0.0.1 ou ::1. Le proxy est sans mot de passe.");
            var chosen=list.CheckedItems.Cast<Card>().Select(c=>c.Id).ToArray();
            if(chosen.Length==0)throw new IOException("Cochez au moins une carte Ethernet.");
            int n=(int)port.Value;
            if(address.ToString()!=ip || n!=number || !ids.SequenceEqual(chosen)){
                bool running=engine!=null;
                if(Endpoint!=new IPEndPoint(address,n).ToString()){
                    var check=new System.Net.Sockets.TcpListener(address,n);
                    try{check.ExclusiveAddressUse=true;check.Start();}finally{check.Stop();}
                }
                Registry.SetValue(Settings,"Proxy",address+"|"+n+"|"+String.Join(",",chosen));
                if(running)StopProxy();
                ip=address.ToString();number=n;ids=chosen;initial=false;
                if(running)StartProxy();else Status("À l’arrêt",false);
            }
            Hide();
        }catch(Exception e){Error(e);}
    }
    void Remove(){
        if(MessageBox.Show("Voulez-vous vraiment arrêter le proxy, retirer son icône et supprimer le démarrage automatique à l’ouverture de votre session Windows ?\n\nVos réglages et le raccourci du Bureau seront conservés.","Retirer Dispatch V2",MessageBoxButtons.YesNo,MessageBoxIcon.Warning,MessageBoxDefaultButton.Button2)!=DialogResult.Yes)return;
        try{Auto(false);Quit();}catch(Exception e){Error(e);}
    }
    bool quitting;
    void Quit(){quitting=true;tray.Visible=false;Application.ExitThread();}
    void Add(Control c,int x,int y,int w,int h,string text){
        c.SetBounds(x,y,w,h);if(text!=null)c.Text=text;Controls.Add(c);
    }
    DispatchTray(){
        LoadConfig();
        Text="Dispatch V2  ·  Proxy SOCKS5";Font=new Font("Segoe UI",10);
        AutoScaleMode=AutoScaleMode.Dpi;AutoScaleDimensions=new SizeF(96,96);
        ClientSize=new Size(480,428);FormBorderStyle=FormBorderStyle.FixedDialog;
        StartPosition=FormStartPosition.CenterScreen;MaximizeBox=false;MinimizeBox=false;
        BackColor=Color.White;ForeColor=Color.FromArgb(22,42,60);
        Add(indicator,22,18,330,32,"");indicator.TextAlign=ContentAlignment.MiddleLeft;
        Add(power,354,18,104,34,null);power.Click+=(s,e)=>Toggle();
        Add(new Label(),22,68,295,23,"Adresse locale SOCKS5");Add(new Label(),354,68,104,23,"Port");
        Add(host,22,93,312,30,null);Add(port,354,93,104,30,null);
        Add(new Label(),22,140,432,24,"Cartes Ethernet physiques à utiliser");
        Add(list,22,166,436,144,null);
        Add(new Label{ForeColor=Color.DimGray},22,320,436,44,"Modifier les réglages relance le proxy s’il est actif et coupe les connexions en cours.");
        var cancel=new Button();var apply=new Button{BackColor=Color.Teal,ForeColor=Color.White,FlatStyle=FlatStyle.Flat};
        Add(cancel,200,374,108,36,"Annuler");Add(apply,318,374,140,36,"Enregistrer");
        apply.Click+=(s,e)=>Apply();cancel.Click+=(s,e)=>Hide();AcceptButton=apply;CancelButton=cancel;
        FormClosing+=(s,e)=>{if(!quitting && e.CloseReason==CloseReason.UserClosing){e.Cancel=true;Hide();}};
        var menu=new ContextMenuStrip();
        state.Enabled=false;menu.Items.Add(state);
        menu.Items.Add("Configurer…",null,(s,e)=>OpenSettings());
        toggle.Click+=(s,e)=>Toggle();menu.Items.Add(toggle);
        menu.Items.Add(new ToolStripSeparator());
        menu.Opening+=(s,e)=>{startup.Checked=AutoOn();};
        startup.Text="Démarrer à l’ouverture de session";
        startup.Click+=(s,e)=>{try{
            bool enable=!AutoOn();
            if(enable || MessageBox.Show("Désactiver le démarrage automatique pour votre session Windows ?","Dispatch V2",MessageBoxButtons.YesNo,MessageBoxIcon.Question,MessageBoxDefaultButton.Button2)==DialogResult.Yes)Auto(enable);
        }catch(Exception err){Error(err);}};
        menu.Items.Add(startup);
        menu.Items.Add("Retirer l’icône et le démarrage automatique…",null,(s,e)=>Remove());
        menu.Items.Add("Quitter pour cette session",null,(s,e)=>Quit());
        tray.ContextMenuStrip=menu;tray.MouseClick+=(s,e)=>{if(e.Button==MouseButtons.Left)OpenSettings();};
        Status("À l’arrêt",false);tray.Visible=true;
    }
}
