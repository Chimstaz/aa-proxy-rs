//use nix::sys::signal::{kill as nix_kill, Signal};
//use nix::unistd::Pid;
//use shell_words;
//use simplelog::*;
//use std::path::PathBuf;
//use tokio::fs;
//use tokio::process::{Child, Command};
//use tokio::sync::mpsc;
//use tokio::sync::mpsc::Sender;
//use tokio::time::{sleep, Duration};
//
//// protobuf stuff:
//include!(concat!(env!("OUT_DIR"), "/protos/mod.rs"));
//use crate::ev::protos::*;
//use crate::ev::SensorMessageId::*;
//use crate::mitm::Packet;
//use crate::mitm::{ENCRYPTED, FRAME_TYPE_FIRST, FRAME_TYPE_LAST};
//use protobuf::Message;
//
//use serde::Deserialize;
//
//pub static FORD_EV_MODEL: &[u8] = include_bytes!("protos/ford_ev_model.bin");
//pub const EV_MODEL_FILE: &str = "/etc/aa-proxy-rs/ev_model.bin";
////pub static FFMPEG_CMD: &str = "ffmpeg -f h264 -i - -vf \"drawtext=fontfile=/usr/share/fonts/TTF/Vera.ttf:text='DPF 00':fontcolor=white:fontsize=24:box=1:boxcolor=black@0.5:boxborderw=5:x=((w-text_w)*98/100):y=(h*2/100)\" -vcodec h264 -movflags +faststart -profile:v baseline -y -f h264 pipe:1";
//pub static FFMPEG_CMD: &str = "tee"
//
//// module name for logging engine
//const NAME: &str = "<i><bright-black> video: </>";
//
//// Just a generic Result type to ease error handling for us. Errors in multithreaded
//// async contexts needs some extra restrictions
//type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
//
//#[derive(Debug, Deserialize)]
//pub struct BatteryData {
//    pub battery_level_percentage: Option<f32>,
//    pub battery_level_wh: Option<u64>,
//    pub battery_capacity_wh: Option<u64>,
//    pub reference_air_density: Option<f32>,
//    pub external_temp_celsius: Option<f32>,
//}
//
//#[derive(Debug, Deserialize)]
//pub struct BatteryData {
//    pub battery_level_percentage: Option<f32>,
//    pub battery_level_wh: Option<u64>,
//    pub battery_capacity_wh: Option<u64>,
//    pub reference_air_density: Option<f32>,
//    pub external_temp_celsius: Option<f32>,
//}
//
//#[derive(Debug)]
//pub enum VideoTaskCommand {
//    Start,
//    Stop,
//    CodecConfig(Vec<u8>),
//    Data(u64, Vec<u8>),
//    DataContinue(Vec<u8>),
//    Terminate,
//}
//
//fn scale_percent_to_value(percent: f32, max_value: u64) -> u64 {
//    let scaled = (percent as f64 / 100.0) * max_value as f64;
//    scaled.round() as u64
//}
//
///// EV sensor batch data send
//pub async fn send_ev_data(tx: Sender<Packet>, sensor_ch: u8, batt: BatteryData) -> Result<()> {
//    // obtain binary model data
//    let model_path: PathBuf = PathBuf::from(EV_MODEL_FILE);
//    let data = if fs::try_exists(&model_path).await? {
//        // reading model from file
//        fs::read(&model_path).await?
//    } else {
//        // default initial sample Ford data
//        FORD_EV_MODEL.to_vec()
//    };
//
//    // parse
//    let mut msg = SensorBatch::parse_from_bytes(&data)?;
//
//    // apply our changes
//    if let Some(capacity_wh) = batt.battery_capacity_wh {
//        msg.energy_model_control[0]
//            .u1
//            .as_mut()
//            .unwrap()
//            .u4
//            .as_mut()
//            .unwrap()
//            .u1 = capacity_wh;
//    }
//    if let Some(level_wh) = batt.battery_level_wh {
//        msg.energy_model_control[0]
//            .u1
//            .as_mut()
//            .unwrap()
//            .u3
//            .as_mut()
//            .unwrap()
//            .u1 = level_wh;
//    }
//    if let Some(level) = batt.battery_level_percentage {
//        msg.energy_model_control[0]
//            .u1
//            .as_mut()
//            .unwrap()
//            .u3
//            .as_mut()
//            .unwrap()
//            .u1 = scale_percent_to_value(level, msg.energy_model_control[0].u1.u4.u1);
//    }
//    if let Some(reference_air_density) = batt.reference_air_density {
//        msg.energy_model_control[0].u1.as_mut().unwrap().u6 = reference_air_density;
//    }
//    if let Some(external_temp_celsius) = batt.external_temp_celsius {
//        msg.energy_model_control[0].u1.as_mut().unwrap().u7 = external_temp_celsius;
//    }
//
//    // creating back binary data for sending
//    let mut payload: Vec<u8> = msg.write_to_bytes()?;
//    // add SENSOR header
//    payload.insert(0, ((SENSOR_MESSAGE_BATCH as u16) >> 8) as u8);
//    payload.insert(1, ((SENSOR_MESSAGE_BATCH as u16) & 0xff) as u8);
//
//    let pkt = Packet {
//        channel: sensor_ch,
//        flags: ENCRYPTED | FRAME_TYPE_FIRST | FRAME_TYPE_LAST,
//        final_length: None,
//        payload: payload,
//    };
//    tx.send(pkt).await?;
//    info!("{} injecting ENERGY_MODEL_DATA packet...", NAME);
//
//    Ok(())
//}
//
//fn spawn_ffmpeg() -> Option<Child> {
//    match shell_words::split(FFMPEG_CMD) {
//        Ok(tokens) if !tokens.is_empty() => {
//            let program = &tokens[0];
//            let args = &tokens[1..];
//            info!("{} starting process: {} {:?}", NAME, program, args);
//
//            let process = Command::new(program)
//                .args(args)
//                .stdout(Stdio::piped())
//                .stdin(Stdio::piped())
//                .spawn()
//                .expect("Failed to start process");
//
//            Some(process)
//        }
//        _ => None
//    }
//}
//
//pub async fn spawn_video_task() -> (
//    tokio::task::JoinHandle<()>,
//    tokio::sync::mpsc::Sender<VideoTaskCommand>,
//    tokio::sync::mpsc::Receiver<Packet>,
//) {
//    let (tx, mut rx) = mpsc::channel::<VideoTaskCommand>(10);
//    let (mut video_out_tx, video_out_rx) = mpsc::channel::<Packet>(10);
//
//    let arc_video_out_tx = Arc::new(video_out_tx);
//    // spawn task where
//    // select
//    // rx.recv() -- video packets from proxy, parse them, put data into stdin_ffmpeg
//    //           -- start/stop ffmpeg child if required
//    // stdout_ffmpeg.read() -- convert to packets and send back to mitm
//
//    let handle = tokio::spawn(async move {
//        let mut child: Option<Child> = None;
//
//        'task_loop: loop {
//            let mut child: Child = while let Some(cmd) = rx.recv().await {
//                match cmd {
//                    VideoTaskCommand::Start => {
//                        // create child and break/ break return it
//                        match spawn_ffmpeg() {
//                            Some(proc) => break proc,
//                            _ => ()
//                        }
//                    }
//
//                    VideoTaskCommand::Terminate => {
//                        info!("{} terminating task...", NAME);
//                        break 'task_loop;
//                    }
//                    _ => ()
//                }
//            }
//            let mut ff_stdin = child.stdin.take().except("stdin not captured");
//            let ff_stdout = child.stdout.take().except("stdout not captured");
//            // copy for stdout_task
//            let video_out_tx_copy = arc_video_out_tx.clone();
//            let stdout_task = tokio::spawn(async move {
//                let stdout = BufReader::new(ff_stdout);
//                let mut line = String::new();
//                loop {
//                    line.clear();
//                    match stdout.read_line(&mut line) {
//                        Err(err) => return Err(err),
//                        Ok(0) => return Ok(()),
//                        Ok(_) => {
//                            video_out_tx_copy.send(line);
//                            println("{}", line);
//                        },
//                    }
//                }
//            });
//
//            loop {
//                tokio::select! {
//                    Some(mut cmd) = rx.recv() => {
//                        match cmd {
//                            VideoTaskCommand::Start => {
//                                if let Some(pid) = child.id() {
//                                    let _ = nix_kill(Pid::from_raw(pid as i32), Signal::SIGKILL);
//                                    let _ = child.wait().await;
//                                }
//                                match spawn_ffmpeg() {
//                                    Some(proc) => child = proc,
//                                    _ => break
//                                }
//                                ff_stdin = child.stdin.take().except("stdin not captured");
//                                ff_stdout = child.stdout.take().except("stdout not captured");
//                                // stop child and replace it with new one
//                            }
//
//                            VideoTaskCommand::Stop => {
//                                if let Some(pid) = child.id() {
//                                    let _ = nix_kill(Pid::from_raw(pid as i32), Signal::SIGKILL);
//                                    let _ = child.wait().await;
//                                }
//                                break;
//                                // stop child and break
//                            }
//
//                            VideoTaskCommand::CodecConfig(data) => {
//                                // send data to ffmpeg
//                            }
//
//                            VideoTaskCommand::Data(timestamp, data) => {
//                                // send data to ffmpeg, save timestamp
//                            }
//
//                            VideoTaskCommand::DataContinue(data) => {
//                                // send data to ffmpeg
//                            }
//
//                            VideoTaskCommand::Terminate => {
//                                info!("{} terminating task...", NAME);
//                                if let Some(pid) = child.id() {
//                                    let _ = nix_kill(Pid::from_raw(pid as i32), Signal::SIGKILL);
//                                    let _ = child.wait().await;
//                                }
//                                break 'task_loop;
//                            }
//                        }
//                    }
//                    // handle incoming data from ffmpeg
//                }
//            }
//        }
//        info!("{} task finished.", NAME);
//    });
//    let handle = tokio::spawn(async move {
//        let mut child: Option<Child> = None;
//
//        while let Some(cmd) = rx.recv().await {
//            match cmd {
//                EvTaskCommand::Start(cmd_line) => {
//                    if child.is_some() {
//                        info!("{} process already running.", NAME);
//                    } else {
//                        match shell_words::split(&cmd_line) {
//                            Ok(tokens) if !tokens.is_empty() => {
//                                let program = &tokens[0];
//                                let args = &tokens[1..];
//                                info!("{} starting process: {} {:?}", NAME, program, args);
//
//                                let process = Command::new(program)
//                                    .args(args)
//                                    .spawn()
//                                    .expect("Failed to start process");
//
//                                child = Some(process);
//                            }
//                            Ok(_) => {
//                                info!("{} empty command string, nothing to run.", NAME);
//                            }
//                            Err(e) => {
//                                error!("{} failed to parse command: {:?}", NAME, e);
//                            }
//                        }
//                    }
//                }
//
//                EvTaskCommand::Stop => {
//                    if let Some(mut proc) = child.take() {
//                        if let Some(pid) = proc.id() {
//                            info!("{} sending SIGTERM to process {}", NAME, pid);
//                            let _ = nix_kill(Pid::from_raw(pid as i32), Signal::SIGTERM);
//                            sleep(Duration::from_secs(2)).await;
//
//                            match proc.try_wait() {
//                                Ok(Some(status)) => {
//                                    info!("{} process exited with status: {:?}", NAME, status);
//                                }
//                                Ok(None) => {
//                                    info!("{} process still running, sending SIGKILL...", NAME);
//                                    let _ = nix_kill(Pid::from_raw(pid as i32), Signal::SIGKILL);
//                                    let _ = proc.wait().await;
//                                    info!("{} process killed.", NAME);
//                                }
//                                Err(e) => {
//                                    error!("{} error checking process status: {:?}", NAME, e);
//                                }
//                            }
//                        } else {
//                            info!("{} process has no PID (already exited?)", NAME);
//                        }
//                    } else {
//                        info!("{} no process to stop.", NAME);
//                    }
//                }
//
//                EvTaskCommand::Terminate => {
//                    info!("{} terminating task...", NAME);
//                    if let Some(mut proc) = child.take() {
//                        if let Some(pid) = proc.id() {
//                            let _ = nix_kill(Pid::from_raw(pid as i32), Signal::SIGKILL);
//                            let _ = proc.wait().await;
//                        }
//                    }
//                    break;
//                }
//            }
//        }
//
//        info!("{} task finished.", NAME);
//    });
//
//    (handle, tx, video_out_rx)
//}

use bytes::{BytesMut, BufMut};
use std::collections::VecDeque;
use std::process::Stdio;
use shell_words;
use simplelog::*;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::Command;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use crate::mitm::Packet;
use crate::mitm::{ENCRYPTED, FRAME_TYPE_FIRST, FRAME_TYPE_LAST, FRAME_TYPE_MASK};
use crate::mitm::protos::MediaMessageId::*;

/// Commands sent to the background task to manage the process.
#[derive(Debug)]
pub enum VideoTaskCommand {
    /// Spawns the underlying process.
    Start(u8, String),
    /// Kills the underlying process if it is running.
    Stop,
    /// Sends data to the standard input of the process.
//    SendData(String),
    CodecConfig(Vec<u8>),
    Data(u64, Vec<u8>),
    DataContinue(Vec<u8>),
    /// Gracefully exits the background task loop.
    TerminateTask,
}
//#[derive(Debug)]
//pub enum VideoTaskCommand {
//    Start,
//    Stop,
//    CodecConfig(Vec<u8>),
//    Data(u64, Vec<u8>),
//    DataContinue(Vec<u8>),
//    Terminate,
//}
//zerolatency Flag	FFmpeg -x264opts / Flag	Effect
//--bframes 0	-bf 0	Removes B-frames (reduces delay by avoiding frame reordering).
//--force-cfr	-constant_rate_factor 1	Forces Constant Frame Rate (usually default).
//--no-mbtree	-x264opts "no-mbtree"	Disables multi-frame lookahead for rate control.
//--sync-lookahead 0	-x264opts "sync-lookahead=0"	Disables threaded lookahead.
//--sliced-threads	-slices 4 (or similar)	Encodes frames in parallel "slices" rather than whole frames.
//--rc-lookahead 0	-rc-lookahead 0	Tells the rate controller not to look ahead at future frames.
pub static FFMPEG_CMD: &str = "stdbuf -oL ffmpeg -loglevel level+error -r 250 -probesize 32 -analyzeduration 0 -flags low_delay -f h264 -i - -vf \"drawtext=fontfile=/usr/share/fonts/TTF/Vera.ttf:textfile='/dev/shm/ffmpeg.txt':reload=1:fontcolor=white:fontsize=24:box=1:boxcolor=black@0.5:boxborderw=5:x=((w-text_w)*98/100):y=(h*2/100)\" -vcodec h264 -profile:v baseline -rc-lookahead 0 -x264opts \"no-mbtree:sync-lookahead=0:nal-hrd=cbr:force-cfr=1:sliced-threads=1\" -bf 0 -slices 0 -threads 1 -y -f h264 pipe:1";
//pub static FFMPEG_CMD: &str = "tee video-tee.bin";

const NAME: &str = "<i><bright-black> video: </>";

/// The 4-byte pattern that delimits our chunks.
const PATTERN_LONG: &[u8; 4] = &[0x00, 0x00, 0x00, 0x01];
const PATTERN_SHORT: &[u8; 4] = &[0x80, 0x00, 0x00, 0x01];
/// The maximum size of a chunk before we force a split.
const MAX_CHUNK_SIZE: usize = 0x4000;

/// Spawns the background task and returns the handle and communication channels.
pub fn spawn_video_task() -> (
    JoinHandle<()>,
    mpsc::Sender<VideoTaskCommand>,
    mpsc::Receiver<Packet>,
) {
    let (cmd_tx, mut cmd_rx) = mpsc::channel::<VideoTaskCommand>(32);
    let (out_tx, out_rx) = mpsc::channel::<Packet>(32);

    let handle = tokio::spawn(async move {
        let mut child = None;
        let mut stdin_writer = None;
        let mut stdout_stream: Option<tokio::process::ChildStdout> = None;

        let mut channel = 0;
        let mut timestamps: VecDeque<u64> = VecDeque::new();
        let mut config_request = 0;

        // A dedicated buffer for accumulating stream bytes
        let mut buffer = BytesMut::with_capacity(0x41000);

        //let video_file_in = File::create("video-in.bin");
        //let video_file_out = File::create("video-out.bin");

        loop {
            tokio::select! {
                // 1. Listen for commands from the sender pipe
                cmd_opt = cmd_rx.recv() => {
                    match cmd_opt {
                        Some(VideoTaskCommand::Start(new_channel, cmd)) => {
                            if child.is_none() {
                                channel = new_channel;
                                timestamps.clear();
                                // Spawning ffmpeg
                                //match shell_words::split(&FFMPEG_CMD) {
                                match shell_words::split(&cmd) {
                                    Ok(tokens) if !tokens.is_empty() => {
                                        let program = &tokens[0];
                                        let args = &tokens[1..];
                                        info!("{} starting process: {} {:?}", NAME, program, args);
                                        match Command::new(program)
                                            .args(args)
                                            .stdin(Stdio::piped())
                                            .stdout(Stdio::piped())
                                            .kill_on_drop(true) // Ensure child dies if the task drops unexpectedly
                                            .spawn()
                                        {
                                            Ok(mut c) => {
                                                // Take ownership of stdin and stdout
                                                stdout_stream = c.stdout.take();
                                                stdin_writer = c.stdin.take();
                                                child = Some(c);
                                                buffer.clear();
                                            }
                                            Err(e) => error!("{} failed to spawn process: {:?}", NAME, e),
                                        }
                                    }
                                    Ok(_) => {
                                        info!("{} empty command string, nothing to run.", NAME);
                                    }
                                    Err(e) => {
                                        error!("{} failed to parse command: {:?}", NAME, e);
                                    }
                                }
                            }
                        }
                        Some(VideoTaskCommand::Stop) => {
                            if let Some(mut c) = child.take() {
                                let _ = c.kill().await;
                            }
                            stdin_writer = None;
                            stdout_stream = None;
                        }
//                        Some(VideoTaskCommand::SendData(data)) => {
//                            if let Some(ref mut stdin) = stdin_writer {
//                                // Write data to the process and append a newline
//                                let _ = stdin.write_all(data.as_bytes()).await;
//                                let _ = stdin.write_all(b"\n").await;
//                            }
//                        }
                        Some(VideoTaskCommand::CodecConfig(data)) => {
                            if let Some(ref mut stdin) = stdin_writer {
                                config_request = config_request + 1;
                                //info!("{} RX Config {}", NAME, config_request);
                                // Write data to the process
                                let _ = stdin.write_all(&data).await;
                                let _ = stdin.flush().await;
                                //video_file_in.as_ref().expect("failed in write").write_all(&data);
                            }
                        }
                        Some(VideoTaskCommand::Data(timestamp, data)) => {
                            if let Some(ref mut stdin) = stdin_writer {
                                //info!("{} RX frame {}", NAME, timestamp);
                                timestamps.push_back(timestamp);
                                let _ = stdin.write_all(&data).await;
                                let _ = stdin.flush().await;
                                // Write data to the process
                                //if fin {
                                //    let _ = stdin.write_all(&data).await;
                                //    let _ = stdin.flush().await;
                                //} else {
                                //    in_buffer.clear();
                                //    in_buffer.put_slice(&data);
                                //}
                                //video_file_in.as_ref().expect("failed in write").write_all(&data);
                            }
                        }
                        Some(VideoTaskCommand::DataContinue(data)) => {
                            if let Some(ref mut stdin) = stdin_writer {
                                //info!("{} RX frame conn", NAME);
                                let _ = stdin.write_all(&data).await;
                                let _ = stdin.flush().await;
                                // Write data to the process
                                //if fin {
                                //    let _ = stdin.write_all(&in_buffer).await;
                                //    let _ = stdin.write_all(&data).await;
                                //    let _ = stdin.flush().await;
                                //} else {
                                //    in_buffer.put_slice(&data);
                                //}
                                //video_file_in.as_ref().expect("failed in write").write_all(&data);
                            }
                        }
                        Some(VideoTaskCommand::TerminateTask) | None => {
                            // The channel was closed or termination was requested.
                            // Clean up the process before exiting the loop.
                            if let Some(mut c) = child.take() {
                                let _ = c.kill().await;
                            }
                            break;
                        }
                    }
                }

                // 2. Read raw bytes into the buffer and frame them
                // The `, if stdout_stream.is_some()` syntax dynamically disables this branch
                // when the process isn't running.
                read_res = async { stdout_stream.as_mut().unwrap().read_buf(&mut buffer).await }, if stdout_stream.is_some() => {
                    match read_res {
                        Ok(0) => {
                            // The process closed stdout (EOF).
                            stdout_stream = None;

                            // Flush whatever is left in the buffer as a final chunk
                            if !buffer.is_empty() {
                                //let packet = Packet { data: buffer.to_vec() };
                                //let _ = out_tx.send(packet).await;
                                buffer.clear();
                            }
                        }
                        Ok(_) => {
                            //info!("{} TX recv {} bytes", NAME, n);
                            // Continuously process the buffer until no more patterns are found
                            loop {
                                // If the buffer currently starts with our pattern, we must start searching
                                // *after* it to find the end of the current chunk.
                                let search_start = if buffer.starts_with(PATTERN_LONG) {
                                    PATTERN_LONG.len()
                                } else if buffer.starts_with(PATTERN_SHORT) {
                                    PATTERN_SHORT.len()
                                } else {
                                    0
                                };

                                // Ensure we have enough data to search
                                if search_start <= buffer.len() {
                                    // Use a sliding window to find the pattern
                                    if let Some(pos) = buffer[search_start..].windows(PATTERN_LONG.len()).position(|w| w == PATTERN_SHORT || w == PATTERN_LONG) {
                                        let split_idx = search_start + pos;

                                        // split_to() removes data up to split_idx and returns it.
                                        // The pattern itself remains at the start of `buffer`.
                                        let mut chunk = buffer.split_to(split_idx);
                                        // Replace 0x80 in the first PPS
                                        if let Some(first) = chunk.first_mut() {
                                            if *first == 0x80 {
                                                *first = 0x00;
                                            }
                                        }

                                        //video_file_out.as_ref().expect("failed out write").write_all(&chunk);
                                        // --- MODIFY DATA HERE ---
                                        // Compute header
                                        let mut header = match chunk.get(4) {
                                            Some(0x67) | Some(0x27) => {
                                                // SPS aka Config
                                                if config_request <= 0 {
                                                    // No one is waiting for SPS, just drop it
                                                    info!("{} TX skip config", NAME);
                                                    continue;
                                                }
                                                //info!("{} TX config", NAME);
                                                config_request = config_request - 1;
                                                let mut header = BytesMut::with_capacity(2);
                                                header.put_u16(MEDIA_MESSAGE_CODEC_CONFIG as u16);
                                                header
                                            }
                                            _ => {
                                                // Other data frame
                                                let Some(timestamp) = timestamps.pop_front() else {
                                                    // No one is waiting for the data frame
                                                    info!("{} TX skip frame", NAME);
                                                    continue;
                                                };
                                                //info!("{} TX frame {}", NAME, timestamp);
                                                let mut header = BytesMut::with_capacity(10);
                                                header.put_u16(MEDIA_MESSAGE_DATA as u16);
                                                header.put_u64(timestamp);
                                                header
                                            }
                                        };

                                        let mut flags = ENCRYPTED | FRAME_TYPE_FIRST;
                                        while (flags & FRAME_TYPE_LAST) != FRAME_TYPE_LAST {
                                            let full_len = chunk.len() + header.len();
                                            let chunk_frag = if full_len > MAX_CHUNK_SIZE {
                                                // Fragmented message
                                                if flags & FRAME_TYPE_FIRST == FRAME_TYPE_FIRST {
                                                    let mut frag = Vec::with_capacity(MAX_CHUNK_SIZE);
                                                    frag.extend_from_slice(&header);
                                                    frag.extend_from_slice(&chunk.split_to(MAX_CHUNK_SIZE - header.len()));
                                                    header.clear();
                                                    frag
                                                } else {
                                                    chunk.split_to(MAX_CHUNK_SIZE).to_vec()
                                                }
                                            } else {
                                                // Final fragment (may be the first at the same
                                                // time)
                                                flags = flags | FRAME_TYPE_LAST;
                                                if flags & FRAME_TYPE_FIRST == FRAME_TYPE_FIRST {
                                                    let mut frag = Vec::with_capacity(full_len);
                                                    frag.extend_from_slice(&header);
                                                    frag.extend_from_slice(&chunk);
                                                    frag
                                                } else {
                                                    chunk.to_vec()
                                                }
                                            };
                                            let pkt = Packet {
                                                channel: channel,
                                                flags: flags,
                                                // Add final length to the first packet if
                                                // fragmented
                                                final_length: if (flags & FRAME_TYPE_MASK) == FRAME_TYPE_FIRST { Some(full_len.try_into().unwrap()) } else { None },
                                                payload: chunk_frag,
                                            };
                                            //info!("{} send frame: {}", NAME, pkt);
                                            //info!("{} TX frame frag", NAME);
                                            if out_tx.send(pkt).await.is_err() {
                                                break; // Receiver dropped
                                            }
                                            // First fragment send
                                            flags = flags & !FRAME_TYPE_FIRST;
                                        }

                                        continue; // Check for another complete chunk in the buffer
                                    }
                                }

                                // No more patterns found; break inner loop to read more network data
                                break;
                            }
                        }
                        Err(e) => {
                            eprintln!("Error reading from stdout: {}", e);
                            stdout_stream = None;
                        }
                    }
                }
            }
        }
    });

    (handle, cmd_tx, out_rx)
}
