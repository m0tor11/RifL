use std::fs::{File, OpenOptions};
use std::os::unix::net::UnixListener;
use std::io::{BufRead, BufReader};
use nix::mount::{mount, MsFlags};
use nix::sys::reboot::{reboot, RebootMode};
use nix::sys::wait::{waitpid, WaitPidFlag, WaitStatus};
use std::process::Child;
use std::sync::{Arc, Mutex};
use std::io::Write;
use nix::unistd::Pid;
use nix::sys::signal::{SigSet, Signal,self};

fn fmount(qqq : &str){
    let tt = format!("/{}",qqq);
    let _= mount(Some(qqq), tt.as_str(),Some(qqq), MsFlags::MS_NOSUID | MsFlags::MS_NODEV | MsFlags::MS_NOEXEC, None::<&str>);
}

fn sdown(x : &str, listt : Arc<Mutex<Vec<Service>>>){
    let list = listt.lock().unwrap(); 
    match x{
    "1" => { 
        for i in list.iter() {
            let pid = Pid::from_raw(i.child.id() as i32);
            _ = signal::kill(pid, Signal::SIGTERM);
        }

        match reboot(RebootMode::RB_POWER_OFF) { 
            Ok(_) => tokmsg("[init]shutdown"),
            Err(e) => tokmsg(&format!("[init]Init Error: {}", e))
    }}
    "2" => { 
        for i in list.iter(){
            let pid = Pid::from_raw(i.child.id() as i32);
            _ = signal::kill(pid, Signal::SIGTERM);  
        }

            let _ = reboot(RebootMode::RB_AUTOBOOT); 
            tokmsg("[init]reboot");
        }
         _ => tokmsg(&format!("[init]error{}",x))
        }
}


struct Service{
    name: String,
    child: Child,
    restart: bool,
}


fn new_process(x : &str, list : Arc<Mutex<Vec<Service>>>, res : bool){
    let random_name = x.to_string();
    std::thread::spawn(move || {                                                                                                                 
    let parts: Vec<&str> = random_name.split_whitespace().collect();
    let cmd = parts[0];
    let args = &parts[1..];

    match std::process::Command::new(cmd)
        .args(args)
        .spawn()
        {
            Ok(ch) => {let child = Service {
                name: random_name.to_string(),
                child: ch,
                restart: res,
            };
            list.lock().unwrap().push(child);
            }
            Err(e) => {tokmsg(&format!("failed to spawn {}, {}",cmd,e));} 
        };

    });

}

fn tokmsg(msg : &str){
    if let Ok(mut file) = OpenOptions::new().write(true).open("/dev/kmsg"){
        let _ = writeln!(file, "[init] {}", msg);
    }
}


fn zomb(listt : Arc<Mutex<Vec<Service>>>){
    loop {
        match waitpid(Pid::from_raw(-1), Some(WaitPidFlag::WEXITED)){
            Ok(WaitStatus::StillAlive) => break,
            Ok(WaitStatus::Exited(pid,code)) => {
                let list = listt.lock().unwrap();
                tokmsg(&format!("pid {} exided with {}", pid, code));
                if let Some(idx) = list.iter().position(|s| s.child.id() == pid.as_raw() as u32){

                    let n = list[idx].name.clone();
                    let r = list[idx].restart.clone();
                    drop(list);
                    new_process(&n, Arc::clone(&listt), r);

                }
            }
            Err(nix::errno::Errno::ECHILD) => break,
            Err(e) => {tokmsg(&format!("waitpid error: {} ", e));},
            _ => {}
            
        }
    }
}


fn main() {
    tokmsg("[init]registrating signals...");
    let mut mask = SigSet::empty();
    mask.add(Signal::SIGTERM);
    mask.add(Signal::SIGCHLD);
    mask.add(Signal::SIGUSR2);


    tokmsg("[init]init starting, mounting...");
    fmount("proc");
    let _= mount(Some("sysfs"), "/sys",Some("sysfs"), MsFlags::MS_NOSUID | MsFlags::MS_NODEV | MsFlags::MS_NOEXEC, None::<&str>); 
    let _= mount(Some("devtmpfs"), "/dev",Some("devtmpfs"), MsFlags::MS_NOSUID , None::<&str>); 
    let _= mount(Some("tmpfs"), "/tmp",Some("tmpfs"), MsFlags::MS_NOSUID | MsFlags::MS_NODEV | MsFlags::MS_NOEXEC, None::<&str>);
    let _= mount(Some("tmpfs"), "/run",Some("tmpfs"), MsFlags::MS_NOSUID | MsFlags::MS_NODEV | MsFlags::MS_NOEXEC, None::<&str>); 
    let _= mount(Some("devpts"), "/dev/pts",Some("devpts"), MsFlags::MS_NOSUID | MsFlags::MS_NODEV | MsFlags::MS_NOEXEC, None::<&str>);
    let _= mount(Some("tmpfs"), "/dev/shm",Some("tmpfs"), MsFlags::MS_NOSUID | MsFlags::MS_NODEV | MsFlags::MS_NOEXEC, None::<&str>);
    


    let sock = "/run/init.sock";
    tokmsg("[init]making dirs...");
    for dir in ["/proc", "/sys", "/dev", "/tmp", "/run", "/dev/pts", "/dev/shm"]{
        let _ =    std::fs::create_dir_all(dir);
    }
    tokmsg("[init]creating /run/init.sock ...");
    let _ = std::fs::remove_file(sock);
    let listener = UnixListener::bind(sock).expect("bind");

    tokmsg("[init]staring /bin/sh");
    std::thread::spawn(|| {
        let _ = std::process::Command::new("/bin/sh")
          .arg("-i")
          .status();
                        });


    let autorun = "/etc/init/autorun";


    tokmsg(&format!("starting comands from {}", autorun));
   


    let childs = Arc::new(Mutex::new(Vec::<Service>::new()));
    
    #[allow(clippy::never_loop)] 
    for _ in 1..5{
        let file = match File::open(autorun){
            Ok(f) => f,
            Err(e) => {tokmsg(&format!("[init]error in file: {}",e)); break},
        };

        
        let read = BufReader::new(file);

        for line in read.lines(){
            let line_split;
            match line {
            Ok(l) => {
        
                line_split = l.split(',').collect::<Vec<_>>();
                
                if line_split.is_empty(){
                    tokmsg("[init] empty command, skip");
                }

                else {
                    let mut rest : bool = false;

                        
                    if line_split.len() == 2 && line_split[1] == "true"{  
                        rest = true;
                        }   

                    new_process(line_split[0].trim(), Arc::clone(&childs), rest);
                        }

                }
            Err(e) => {tokmsg(&format!("[init]error in file: {}",e));}
        };
    }
        break;
}   
    let idk = childs.clone(); 

    std::thread::spawn(move ||{
    for stream in listener.incoming(){
        match stream {
            Ok(stream) => {
                tokmsg("[init]stream ok");
                let mut reader = BufReader::new(stream);
                let mut l = String::new();

                let _ = reader.read_line(&mut l);
                let cmd = l.trim();
                sdown(cmd, idk.clone());
                
            },
            
            Err(e) => tokmsg(&format!("[init]stream error: {}", e)),
        }
    }
    });


    match mask.wait(){
        Ok(Signal::SIGCHLD) => {
            zomb(childs.clone());
        }
        
        Ok(Signal::SIGTERM) => {
            sdown("2",childs.clone());
        }

        Ok(Signal::SIGUSR2) => {
            sdown("1",childs.clone());
        }
        Ok(_) => {}
        Err(_) => {
            tokmsg("[init]error in signals");   
        }


    }

}
