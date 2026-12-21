//! Framework class hierarchy, interfaces and static constants for classes that
//! KITE implements on the host instead of loading from the APK.
use super::vm::{Native, Ref, Sym, Vm, VR};

const SUPERS: &[(&str, &str)] = &[
    ("Ljava/lang/String;", "Ljava/lang/Object;"),
    ("Ljava/lang/Integer;", "Ljava/lang/Number;"),
    ("Ljava/lang/Long;", "Ljava/lang/Number;"),
    ("Ljava/lang/Float;", "Ljava/lang/Number;"),
    ("Ljava/lang/Double;", "Ljava/lang/Number;"),
    ("Ljava/lang/Short;", "Ljava/lang/Number;"),
    ("Ljava/lang/Byte;", "Ljava/lang/Number;"),
    ("Ljava/math/BigInteger;", "Ljava/lang/Number;"),
    ("Ljava/math/BigDecimal;", "Ljava/lang/Number;"),
    ("Ljava/util/concurrent/atomic/AtomicInteger;", "Ljava/lang/Number;"),
    ("Ljava/util/concurrent/atomic/AtomicLong;", "Ljava/lang/Number;"),
    ("Ljava/lang/Exception;", "Ljava/lang/Throwable;"),
    ("Ljava/lang/Error;", "Ljava/lang/Throwable;"),
    ("Ljava/lang/RuntimeException;", "Ljava/lang/Exception;"),
    ("Landroid/util/AndroidException;", "Ljava/lang/Exception;"),
    ("Landroid/content/pm/PackageManager$NameNotFoundException;", "Landroid/util/AndroidException;"),
    ("Ljava/lang/NullPointerException;", "Ljava/lang/RuntimeException;"),
    ("Ljava/lang/IllegalArgumentException;", "Ljava/lang/RuntimeException;"),
    ("Ljava/lang/NumberFormatException;", "Ljava/lang/IllegalArgumentException;"),
    ("Ljava/lang/IllegalStateException;", "Ljava/lang/RuntimeException;"),
    ("Ljava/lang/ArithmeticException;", "Ljava/lang/RuntimeException;"),
    ("Ljava/lang/ClassCastException;", "Ljava/lang/RuntimeException;"),
    ("Ljava/lang/IndexOutOfBoundsException;", "Ljava/lang/RuntimeException;"),
    ("Ljava/lang/ArrayIndexOutOfBoundsException;", "Ljava/lang/IndexOutOfBoundsException;"),
    ("Ljava/lang/StringIndexOutOfBoundsException;", "Ljava/lang/IndexOutOfBoundsException;"),
    ("Ljava/lang/NegativeArraySizeException;", "Ljava/lang/RuntimeException;"),
    ("Ljava/lang/UnsupportedOperationException;", "Ljava/lang/RuntimeException;"),
    ("Ljava/lang/SecurityException;", "Ljava/lang/RuntimeException;"),
    ("Ljava/util/ConcurrentModificationException;", "Ljava/lang/RuntimeException;"),
    ("Ljava/util/NoSuchElementException;", "Ljava/lang/RuntimeException;"),
    ("Ljava/lang/InterruptedException;", "Ljava/lang/Exception;"),
    ("Ljava/lang/CloneNotSupportedException;", "Ljava/lang/Exception;"),
    ("Ljava/lang/ReflectiveOperationException;", "Ljava/lang/Exception;"),
    ("Ljava/lang/ClassNotFoundException;", "Ljava/lang/ReflectiveOperationException;"),
    ("Ljava/lang/NoSuchMethodException;", "Ljava/lang/ReflectiveOperationException;"),
    ("Ljava/lang/NoSuchFieldException;", "Ljava/lang/ReflectiveOperationException;"),
    ("Ljava/lang/IllegalAccessException;", "Ljava/lang/ReflectiveOperationException;"),
    ("Ljava/lang/InstantiationException;", "Ljava/lang/ReflectiveOperationException;"),
    ("Ljava/io/IOException;", "Ljava/lang/Exception;"),
    ("Ljava/io/FileNotFoundException;", "Ljava/io/IOException;"),
    ("Ljava/io/EOFException;", "Ljava/io/IOException;"),
    ("Ljava/net/MalformedURLException;", "Ljava/io/IOException;"),
    ("Ljava/net/UnknownHostException;", "Ljava/io/IOException;"),
    ("Ljava/net/SocketTimeoutException;", "Ljava/io/IOException;"),
    ("Lorg/json/JSONException;", "Ljava/lang/Exception;"),
    ("Ljava/lang/LinkageError;", "Ljava/lang/Error;"),
    ("Ljava/lang/UnsatisfiedLinkError;", "Ljava/lang/LinkageError;"),
    ("Ljava/lang/NoClassDefFoundError;", "Ljava/lang/LinkageError;"),
    ("Ljava/lang/ExceptionInInitializerError;", "Ljava/lang/LinkageError;"),
    ("Ljava/lang/IncompatibleClassChangeError;", "Ljava/lang/LinkageError;"),
    ("Ljava/lang/AbstractMethodError;", "Ljava/lang/IncompatibleClassChangeError;"),
    ("Ljava/lang/NoSuchMethodError;", "Ljava/lang/IncompatibleClassChangeError;"),
    ("Ljava/lang/NoSuchFieldError;", "Ljava/lang/IncompatibleClassChangeError;"),
    ("Ljava/lang/InstantiationError;", "Ljava/lang/IncompatibleClassChangeError;"),
    ("Ljava/lang/VirtualMachineError;", "Ljava/lang/Error;"),
    ("Ljava/lang/OutOfMemoryError;", "Ljava/lang/VirtualMachineError;"),
    ("Ljava/lang/StackOverflowError;", "Ljava/lang/VirtualMachineError;"),
    ("Ljava/lang/AssertionError;", "Ljava/lang/Error;"),
    ("Landroid/database/SQLException;", "Ljava/lang/RuntimeException;"),
    ("Landroid/content/ActivityNotFoundException;", "Ljava/lang/RuntimeException;"),
    ("Landroid/content/res/Resources$NotFoundException;", "Ljava/lang/RuntimeException;"),
    ("Ljava/util/ArrayList;", "Ljava/util/AbstractList;"),
    ("Ljava/util/LinkedList;", "Ljava/util/AbstractList;"),
    ("Ljava/util/Vector;", "Ljava/util/AbstractList;"),
    ("Ljava/util/Stack;", "Ljava/util/Vector;"),
    ("Ljava/util/ArrayDeque;", "Ljava/util/AbstractCollection;"),
    ("Ljava/util/concurrent/CopyOnWriteArrayList;", "Ljava/lang/Object;"),
    ("Ljava/util/AbstractList;", "Ljava/util/AbstractCollection;"),
    ("Ljava/util/HashSet;", "Ljava/util/AbstractSet;"),
    ("Ljava/util/LinkedHashSet;", "Ljava/util/HashSet;"),
    ("Ljava/util/TreeSet;", "Ljava/util/AbstractSet;"),
    ("Ljava/util/AbstractSet;", "Ljava/util/AbstractCollection;"),
    ("Ljava/util/HashMap;", "Ljava/util/AbstractMap;"),
    ("Ljava/util/LinkedHashMap;", "Ljava/util/HashMap;"),
    ("Ljava/util/TreeMap;", "Ljava/util/AbstractMap;"),
    ("Ljava/util/Hashtable;", "Ljava/util/Dictionary;"),
    ("Ljava/util/concurrent/ConcurrentHashMap;", "Ljava/util/AbstractMap;"),
    ("Ljava/util/WeakHashMap;", "Ljava/util/AbstractMap;"),
    ("Ljava/util/EnumMap;", "Ljava/util/AbstractMap;"),
    ("Ljava/util/Properties;", "Ljava/util/Hashtable;"),
    ("Ljava/lang/StringBuilder;", "Ljava/lang/AbstractStringBuilder;"),
    ("Ljava/lang/StringBuffer;", "Ljava/lang/AbstractStringBuilder;"),
    ("Ljava/lang/Thread;", "Ljava/lang/Object;"),
    ("Landroid/os/HandlerThread;", "Ljava/lang/Thread;"),
    ("Ljava/util/Timer;", "Ljava/lang/Object;"),
    ("Ljava/util/TimerTask;", "Ljava/lang/Object;"),
    ("Ljava/security/SecureRandom;", "Ljava/util/Random;"),
    ("Ljava/util/concurrent/ThreadLocalRandom;", "Ljava/util/Random;"),
    ("Ljava/io/FileInputStream;", "Ljava/io/InputStream;"),
    ("Ljava/io/ByteArrayInputStream;", "Ljava/io/InputStream;"),
    ("Ljava/io/BufferedInputStream;", "Ljava/io/FilterInputStream;"),
    ("Ljava/io/DataInputStream;", "Ljava/io/FilterInputStream;"),
    ("Ljava/io/FilterInputStream;", "Ljava/io/InputStream;"),
    ("Ljava/io/FileOutputStream;", "Ljava/io/OutputStream;"),
    ("Ljava/io/ByteArrayOutputStream;", "Ljava/io/OutputStream;"),
    ("Ljava/io/BufferedOutputStream;", "Ljava/io/FilterOutputStream;"),
    ("Ljava/io/DataOutputStream;", "Ljava/io/FilterOutputStream;"),
    ("Ljava/io/FilterOutputStream;", "Ljava/io/OutputStream;"),
    ("Ljava/io/PrintStream;", "Ljava/io/FilterOutputStream;"),
    ("Ljava/io/InputStreamReader;", "Ljava/io/Reader;"),
    ("Ljava/io/BufferedReader;", "Ljava/io/Reader;"),
    ("Ljava/io/StringReader;", "Ljava/io/Reader;"),
    ("Ljava/io/FileReader;", "Ljava/io/InputStreamReader;"),
    ("Ljava/io/OutputStreamWriter;", "Ljava/io/Writer;"),
    ("Ljava/io/BufferedWriter;", "Ljava/io/Writer;"),
    ("Ljava/io/FileWriter;", "Ljava/io/OutputStreamWriter;"),
    ("Ljava/io/PrintWriter;", "Ljava/io/Writer;"),
    ("Ljava/io/StringWriter;", "Ljava/io/Writer;"),
    ("Ljava/net/HttpURLConnection;", "Ljava/net/URLConnection;"),
    ("Ljavax/net/ssl/HttpsURLConnection;", "Ljava/net/HttpURLConnection;"),
    ("Ljava/text/SimpleDateFormat;", "Ljava/text/DateFormat;"),
    ("Ljava/text/DecimalFormat;", "Ljava/text/NumberFormat;"),
    ("Ljava/util/GregorianCalendar;", "Ljava/util/Calendar;"),
    // android.content
    ("Landroid/content/ContextWrapper;", "Landroid/content/Context;"),
    ("Landroid/view/ContextThemeWrapper;", "Landroid/content/ContextWrapper;"),
    ("Landroid/app/Activity;", "Landroid/view/ContextThemeWrapper;"),
    ("Landroid/app/Application;", "Landroid/content/ContextWrapper;"),
    ("Landroid/app/Service;", "Landroid/content/ContextWrapper;"),
    ("Landroid/app/ListActivity;", "Landroid/app/Activity;"),
    ("Landroid/app/NativeActivity;", "Landroid/app/Activity;"),
    ("Landroid/preference/PreferenceActivity;", "Landroid/app/ListActivity;"),
    ("Landroid/app/Dialog;", "Ljava/lang/Object;"),
    ("Landroid/app/AlertDialog;", "Landroid/app/Dialog;"),
    ("Landroid/app/ProgressDialog;", "Landroid/app/AlertDialog;"),
    ("Landroid/app/DatePickerDialog;", "Landroid/app/AlertDialog;"),
    ("Landroid/app/TimePickerDialog;", "Landroid/app/AlertDialog;"),
    ("Landroid/app/Fragment;", "Ljava/lang/Object;"),
    ("Landroid/app/DialogFragment;", "Landroid/app/Fragment;"),
    ("Landroid/app/IntentService;", "Landroid/app/Service;"),
    ("Landroid/os/CountDownTimer;", "Ljava/lang/Object;"),
    ("Landroid/os/AsyncTask;", "Ljava/lang/Object;"),
    ("Landroid/database/sqlite/SQLiteCursor;", "Landroid/database/AbstractCursor;"),
    ("Landroid/media/MediaPlayer;", "Ljava/lang/Object;"),
    // views
    ("Landroid/view/ViewGroup;", "Landroid/view/View;"),
    ("Landroid/view/SurfaceView;", "Landroid/view/View;"),
    ("Landroid/view/TextureView;", "Landroid/view/View;"),
    ("Landroid/opengl/GLSurfaceView;", "Landroid/view/SurfaceView;"),
    ("Landroid/widget/TextView;", "Landroid/view/View;"),
    ("Landroid/widget/ImageView;", "Landroid/view/View;"),
    ("Landroid/widget/ProgressBar;", "Landroid/view/View;"),
    ("Landroid/widget/Space;", "Landroid/view/View;"),
    ("Landroid/widget/AbsSeekBar;", "Landroid/widget/ProgressBar;"),
    ("Landroid/widget/SeekBar;", "Landroid/widget/AbsSeekBar;"),
    ("Landroid/widget/RatingBar;", "Landroid/widget/AbsSeekBar;"),
    ("Landroid/widget/Button;", "Landroid/widget/TextView;"),
    ("Landroid/widget/EditText;", "Landroid/widget/TextView;"),
    ("Landroid/widget/AutoCompleteTextView;", "Landroid/widget/EditText;"),
    ("Landroid/widget/MultiAutoCompleteTextView;", "Landroid/widget/AutoCompleteTextView;"),
    ("Landroid/widget/CheckedTextView;", "Landroid/widget/TextView;"),
    ("Landroid/widget/Chronometer;", "Landroid/widget/TextView;"),
    ("Landroid/widget/TextClock;", "Landroid/widget/TextView;"),
    ("Landroid/widget/CompoundButton;", "Landroid/widget/Button;"),
    ("Landroid/widget/CheckBox;", "Landroid/widget/CompoundButton;"),
    ("Landroid/widget/RadioButton;", "Landroid/widget/CompoundButton;"),
    ("Landroid/widget/Switch;", "Landroid/widget/CompoundButton;"),
    ("Landroid/widget/ToggleButton;", "Landroid/widget/CompoundButton;"),
    ("Landroid/widget/ImageButton;", "Landroid/widget/ImageView;"),
    ("Landroid/widget/LinearLayout;", "Landroid/view/ViewGroup;"),
    ("Landroid/widget/FrameLayout;", "Landroid/view/ViewGroup;"),
    ("Landroid/widget/RelativeLayout;", "Landroid/view/ViewGroup;"),
    ("Landroid/widget/AbsoluteLayout;", "Landroid/view/ViewGroup;"),
    ("Landroid/widget/GridLayout;", "Landroid/view/ViewGroup;"),
    ("Landroid/widget/TableLayout;", "Landroid/widget/LinearLayout;"),
    ("Landroid/widget/TableRow;", "Landroid/widget/LinearLayout;"),
    ("Landroid/widget/RadioGroup;", "Landroid/widget/LinearLayout;"),
    ("Landroid/widget/NumberPicker;", "Landroid/widget/LinearLayout;"),
    ("Landroid/widget/SearchView;", "Landroid/widget/LinearLayout;"),
    ("Landroid/widget/ScrollView;", "Landroid/widget/FrameLayout;"),
    ("Landroid/widget/HorizontalScrollView;", "Landroid/widget/FrameLayout;"),
    ("Landroid/widget/ViewAnimator;", "Landroid/widget/FrameLayout;"),
    ("Landroid/widget/ViewFlipper;", "Landroid/widget/ViewAnimator;"),
    ("Landroid/widget/ViewSwitcher;", "Landroid/widget/ViewAnimator;"),
    ("Landroid/widget/TextSwitcher;", "Landroid/widget/ViewSwitcher;"),
    ("Landroid/widget/TabHost;", "Landroid/widget/FrameLayout;"),
    ("Landroid/widget/TabWidget;", "Landroid/widget/LinearLayout;"),
    ("Landroid/widget/Toolbar;", "Landroid/view/ViewGroup;"),
    ("Landroid/widget/CalendarView;", "Landroid/widget/FrameLayout;"),
    ("Landroid/widget/DatePicker;", "Landroid/widget/FrameLayout;"),
    ("Landroid/widget/TimePicker;", "Landroid/widget/FrameLayout;"),
    ("Landroid/widget/AdapterView;", "Landroid/view/ViewGroup;"),
    ("Landroid/widget/AbsListView;", "Landroid/widget/AdapterView;"),
    ("Landroid/widget/ListView;", "Landroid/widget/AbsListView;"),
    ("Landroid/widget/GridView;", "Landroid/widget/AbsListView;"),
    ("Landroid/widget/ExpandableListView;", "Landroid/widget/ListView;"),
    ("Landroid/widget/AbsSpinner;", "Landroid/widget/AdapterView;"),
    ("Landroid/widget/Spinner;", "Landroid/widget/AbsSpinner;"),
    ("Landroid/widget/Gallery;", "Landroid/widget/AbsSpinner;"),
    ("Landroid/webkit/WebView;", "Landroid/widget/AbsoluteLayout;"),
    ("Landroid/widget/VideoView;", "Landroid/view/SurfaceView;"),
    ("Landroid/widget/BaseAdapter;", "Ljava/lang/Object;"),
    ("Landroid/widget/ArrayAdapter;", "Landroid/widget/BaseAdapter;"),
    ("Landroid/widget/SimpleAdapter;", "Landroid/widget/BaseAdapter;"),
    ("Landroid/widget/CursorAdapter;", "Landroid/widget/BaseAdapter;"),
    ("Landroid/widget/SimpleCursorAdapter;", "Landroid/widget/ResourceCursorAdapter;"),
    ("Landroid/widget/ResourceCursorAdapter;", "Landroid/widget/CursorAdapter;"),
    ("Landroid/widget/BaseExpandableListAdapter;", "Ljava/lang/Object;"),
    ("Landroid/graphics/drawable/ColorDrawable;", "Landroid/graphics/drawable/Drawable;"),
    ("Landroid/graphics/drawable/BitmapDrawable;", "Landroid/graphics/drawable/Drawable;"),
    ("Landroid/graphics/drawable/GradientDrawable;", "Landroid/graphics/drawable/Drawable;"),
    ("Landroid/graphics/drawable/ShapeDrawable;", "Landroid/graphics/drawable/Drawable;"),
    ("Landroid/graphics/drawable/StateListDrawable;", "Landroid/graphics/drawable/Drawable;"),
    ("Landroid/graphics/drawable/LayerDrawable;", "Landroid/graphics/drawable/Drawable;"),
    ("Landroid/graphics/drawable/VectorDrawable;", "Landroid/graphics/drawable/Drawable;"),
    ("Landroid/graphics/drawable/AnimatedVectorDrawable;", "Landroid/graphics/drawable/Drawable;"),
    ("Landroid/graphics/drawable/AnimationDrawable;", "Landroid/graphics/drawable/Drawable;"),
    ("Landroid/graphics/drawable/RippleDrawable;", "Landroid/graphics/drawable/LayerDrawable;"),
    ("Landroid/graphics/LinearGradient;", "Landroid/graphics/Shader;"),
    ("Landroid/graphics/RadialGradient;", "Landroid/graphics/Shader;"),
    ("Landroid/graphics/BitmapShader;", "Landroid/graphics/Shader;"),
    ("Landroid/graphics/SweepGradient;", "Landroid/graphics/Shader;"),
    ("Landroid/text/SpannableString;", "Ljava/lang/Object;"),
    ("Landroid/text/SpannableStringBuilder;", "Ljava/lang/Object;"),
    ("Landroid/view/animation/AlphaAnimation;", "Landroid/view/animation/Animation;"),
    ("Landroid/view/animation/TranslateAnimation;", "Landroid/view/animation/Animation;"),
    ("Landroid/view/animation/ScaleAnimation;", "Landroid/view/animation/Animation;"),
    ("Landroid/view/animation/RotateAnimation;", "Landroid/view/animation/Animation;"),
    ("Landroid/view/animation/AnimationSet;", "Landroid/view/animation/Animation;"),
    ("Landroid/animation/ValueAnimator;", "Landroid/animation/Animator;"),
    ("Landroid/animation/ObjectAnimator;", "Landroid/animation/ValueAnimator;"),
    ("Landroid/animation/AnimatorSet;", "Landroid/animation/Animator;"),
    ("Landroid/view/inputmethod/InputMethodManager;", "Ljava/lang/Object;"),
];
const IFACES: &[(&str, &[&str])] = &[
    ("Ljava/lang/String;", &["Ljava/lang/CharSequence;", "Ljava/lang/Comparable;", "Ljava/io/Serializable;"]),
    ("Ljava/lang/AbstractStringBuilder;", &["Ljava/lang/CharSequence;", "Ljava/lang/Appendable;"]),
    ("Ljava/lang/Integer;", &["Ljava/lang/Comparable;"]),
    ("Ljava/lang/Long;", &["Ljava/lang/Comparable;"]),
    ("Ljava/lang/Float;", &["Ljava/lang/Comparable;"]),
    ("Ljava/lang/Double;", &["Ljava/lang/Comparable;"]),
    ("Ljava/lang/Boolean;", &["Ljava/lang/Comparable;", "Ljava/io/Serializable;"]),
    ("Ljava/lang/Character;", &["Ljava/lang/Comparable;"]),
    ("Ljava/lang/Enum;", &["Ljava/lang/Comparable;", "Ljava/io/Serializable;"]),
    ("Ljava/lang/Thread;", &["Ljava/lang/Runnable;"]),
    ("Ljava/util/TimerTask;", &["Ljava/lang/Runnable;"]),
    ("Ljava/util/AbstractCollection;", &["Ljava/util/Collection;"]),
    ("Ljava/util/AbstractList;", &["Ljava/util/List;"]),
    ("Ljava/util/ArrayList;", &["Ljava/util/List;", "Ljava/util/RandomAccess;", "Ljava/io/Serializable;", "Ljava/lang/Cloneable;"]),
    ("Ljava/util/LinkedList;", &["Ljava/util/List;", "Ljava/util/Deque;", "Ljava/util/Queue;"]),
    ("Ljava/util/ArrayDeque;", &["Ljava/util/Deque;", "Ljava/util/Queue;"]),
    ("Ljava/util/PriorityQueue;", &["Ljava/util/Queue;", "Ljava/util/Collection;"]),
    ("Ljava/util/concurrent/CopyOnWriteArrayList;", &["Ljava/util/List;"]),
    ("Ljava/util/concurrent/LinkedBlockingQueue;", &["Ljava/util/concurrent/BlockingQueue;", "Ljava/util/Queue;"]),
    ("Ljava/util/concurrent/ConcurrentLinkedQueue;", &["Ljava/util/Queue;"]),
    ("Ljava/util/AbstractSet;", &["Ljava/util/Set;"]),
    ("Ljava/util/TreeSet;", &["Ljava/util/SortedSet;", "Ljava/util/NavigableSet;", "Ljava/util/Set;"]),
    ("Ljava/util/AbstractMap;", &["Ljava/util/Map;"]),
    ("Ljava/util/TreeMap;", &["Ljava/util/SortedMap;", "Ljava/util/NavigableMap;", "Ljava/util/Map;"]),
    ("Ljava/util/Hashtable;", &["Ljava/util/Map;"]),
    ("Ljava/util/concurrent/ConcurrentHashMap;", &["Ljava/util/concurrent/ConcurrentMap;"]),
    ("Ljava/util/List;", &["Ljava/util/Collection;"]),
    ("Ljava/util/Set;", &["Ljava/util/Collection;"]),
    ("Ljava/util/Queue;", &["Ljava/util/Collection;"]),
    ("Ljava/util/Deque;", &["Ljava/util/Queue;"]),
    ("Ljava/util/SortedSet;", &["Ljava/util/Set;"]),
    ("Ljava/util/NavigableSet;", &["Ljava/util/SortedSet;"]),
    ("Ljava/util/SortedMap;", &["Ljava/util/Map;"]),
    ("Ljava/util/NavigableMap;", &["Ljava/util/SortedMap;"]),
    ("Ljava/util/Collection;", &["Ljava/lang/Iterable;"]),
    ("Ljava/util/Iterator;", &[]),
    ("Ljava/util/ListIterator;", &["Ljava/util/Iterator;"]),
    ("Ljava/io/InputStream;", &["Ljava/io/Closeable;"]),
    ("Ljava/io/OutputStream;", &["Ljava/io/Closeable;", "Ljava/io/Flushable;"]),
    ("Ljava/io/Reader;", &["Ljava/io/Closeable;", "Ljava/lang/Readable;"]),
    ("Ljava/io/Writer;", &["Ljava/io/Closeable;", "Ljava/lang/Appendable;"]),
    ("Landroid/view/View;", &["Landroid/graphics/drawable/Drawable$Callback;", "Landroid/view/KeyEvent$Callback;"]),
    ("Landroid/view/ViewGroup;", &["Landroid/view/ViewParent;", "Landroid/view/ViewManager;"]),
    ("Landroid/app/Activity;", &["Landroid/view/Window$Callback;", "Landroid/view/KeyEvent$Callback;", "Landroid/view/View$OnCreateContextMenuListener;"]),
    ("Landroid/app/Dialog;", &["Landroid/content/DialogInterface;", "Landroid/view/Window$Callback;"]),
    ("Landroid/widget/BaseAdapter;", &["Landroid/widget/ListAdapter;", "Landroid/widget/SpinnerAdapter;", "Landroid/widget/Adapter;"]),
    ("Landroid/widget/ListAdapter;", &["Landroid/widget/Adapter;"]),
    ("Landroid/widget/SpinnerAdapter;", &["Landroid/widget/Adapter;"]),
    ("Landroid/widget/ArrayAdapter;", &["Landroid/widget/Filterable;"]),
    ("Landroid/view/SurfaceView;", &[]),
    ("Landroid/text/SpannableString;", &["Ljava/lang/CharSequence;", "Landroid/text/Spannable;"]),
    ("Landroid/text/SpannableStringBuilder;", &["Ljava/lang/CharSequence;", "Landroid/text/Editable;", "Landroid/text/Spannable;"]),
    ("Landroid/text/Editable;", &["Ljava/lang/CharSequence;"]),
    ("Landroid/os/Bundle;", &["Landroid/os/Parcelable;"]),
    ("Landroid/content/Intent;", &["Landroid/os/Parcelable;", "Ljava/lang/Cloneable;"]),
    ("Landroid/database/AbstractCursor;", &["Landroid/database/Cursor;"]),
    ("Landroid/database/sqlite/SQLiteDatabase;", &["Ljava/io/Closeable;"]),
];
const INTERFACES: &[&str] = &[
    "Ljava/lang/Runnable;", "Ljava/lang/CharSequence;", "Ljava/lang/Comparable;", "Ljava/lang/Iterable;",
    "Ljava/lang/Cloneable;", "Ljava/io/Serializable;", "Ljava/lang/Appendable;", "Ljava/lang/AutoCloseable;",
    "Ljava/io/Closeable;", "Ljava/util/Collection;", "Ljava/util/List;", "Ljava/util/Set;", "Ljava/util/Map;",
    "Ljava/util/Map$Entry;", "Ljava/util/Iterator;", "Ljava/util/Queue;", "Ljava/util/Deque;",
    "Ljava/util/Comparator;", "Ljava/util/Enumeration;", "Ljava/util/concurrent/Callable;",
    "Ljava/util/concurrent/Executor;", "Ljava/util/concurrent/ExecutorService;", "Ljava/util/EventListener;",
    "Landroid/view/View$OnClickListener;", "Landroid/view/View$OnLongClickListener;", "Landroid/view/View$OnTouchListener;",
    "Landroid/view/View$OnKeyListener;", "Landroid/content/DialogInterface$OnClickListener;",
    "Landroid/content/DialogInterface;", "Landroid/widget/AdapterView$OnItemClickListener;",
    "Landroid/widget/AdapterView$OnItemSelectedListener;", "Landroid/widget/SeekBar$OnSeekBarChangeListener;",
    "Landroid/widget/CompoundButton$OnCheckedChangeListener;", "Landroid/text/TextWatcher;",
    "Landroid/view/SurfaceHolder$Callback;", "Landroid/view/SurfaceHolder;", "Landroid/hardware/SensorEventListener;",
    "Landroid/opengl/GLSurfaceView$Renderer;", "Landroid/content/SharedPreferences;",
    "Landroid/content/SharedPreferences$Editor;", "Landroid/database/Cursor;", "Landroid/view/Menu;", "Landroid/view/MenuItem;",
    "Landroid/os/Parcelable;", "Landroid/widget/Adapter;", "Landroid/widget/ListAdapter;", "Landroid/view/ViewParent;",
    "Landroid/text/Editable;", "Landroid/text/Spannable;", "Landroid/view/Choreographer$FrameCallback;",
    "Landroid/os/Handler$Callback;", "Landroid/view/GestureDetector$OnGestureListener;",
    "Landroid/view/GestureDetector$OnDoubleTapListener;", "Landroid/widget/RadioGroup$OnCheckedChangeListener;",
    "Landroid/media/MediaPlayer$OnCompletionListener;", "Landroid/media/SoundPool$OnLoadCompleteListener;",
    "Landroid/view/animation/Animation$AnimationListener;", "Landroid/animation/Animator$AnimatorListener;",
    "Landroid/animation/ValueAnimator$AnimatorUpdateListener;", "Landroid/view/ViewTreeObserver$OnGlobalLayoutListener;",
    "Landroid/view/KeyEvent$Callback;", "Landroid/view/Window$Callback;", "Ljavax/microedition/khronos/opengles/GL10;",
    "Landroid/widget/TextView$OnEditorActionListener;", "Landroid/widget/SpinnerAdapter;",
];

pub fn fw_super(name: &str) -> &'static str {
    for (k, v) in SUPERS {
        if *k == name {
            return v;
        }
    }
    if INTERFACES.contains(&name) {
        return "Ljava/lang/Object;";
    }
    if name.ends_with("Exception;") {
        return "Ljava/lang/RuntimeException;";
    }
    if name.ends_with("Error;") {
        return "Ljava/lang/Error;";
    }
    // Unknown androidx and support widgets behave like their framework base.
    let tail = name.rsplit('/').next().unwrap_or("");
    for (prefix, base) in [
        ("AppCompat", ""),
        ("Material", ""),
    ] {
        if let Some(rest) = tail.strip_prefix(prefix) {
            let _ = base;
            let target = format!("Landroid/widget/{rest}");
            for (k, v) in SUPERS {
                if *k == target {
                    let _ = v;
                    return k;
                }
            }
        }
    }
    "Ljava/lang/Object;"
}
pub fn fw_ifaces(name: &str) -> &'static [&'static str] {
    for (k, v) in IFACES {
        if *k == name {
            return v;
        }
    }
    &[]
}
pub fn is_iface(name: &str) -> bool {
    INTERFACES.contains(&name) || (name.contains("$On") && name.ends_with("Listener;")) || name.ends_with("$Callback;")
}

/// Initial host payload for `new-instance` of a framework class.
pub fn new_native(vm: &mut Vm, c: u32) -> Native {
    let name = vm.cname(c);
    match name {
        "Ljava/lang/StringBuilder;" | "Ljava/lang/StringBuffer;" => Native::Sb(String::new()),
        "Ljava/util/ArrayList;" | "Ljava/util/LinkedList;" | "Ljava/util/Vector;" | "Ljava/util/Stack;"
        | "Ljava/util/ArrayDeque;" | "Ljava/util/concurrent/CopyOnWriteArrayList;" | "Ljava/util/PriorityQueue;"
        | "Ljava/util/concurrent/LinkedBlockingQueue;" | "Ljava/util/concurrent/ConcurrentLinkedQueue;"
        | "Ljava/util/concurrent/ArrayBlockingQueue;" | "Ljava/util/concurrent/LinkedBlockingDeque;" => Native::List(vec![]),
        "Ljava/util/HashMap;" | "Ljava/util/LinkedHashMap;" | "Ljava/util/Hashtable;" | "Ljava/util/HashSet;"
        | "Ljava/util/LinkedHashSet;" | "Ljava/util/concurrent/ConcurrentHashMap;" | "Ljava/util/WeakHashMap;"
        | "Ljava/util/IdentityHashMap;" | "Ljava/util/Properties;" | "Landroid/util/SparseArray;"
        | "Landroid/util/SparseIntArray;" | "Landroid/util/SparseBooleanArray;" | "Landroid/util/LongSparseArray;"
        | "Landroid/util/ArrayMap;" | "Landroid/util/ArraySet;" | "Ljava/util/EnumMap;"
        | "Ljava/util/concurrent/CopyOnWriteArraySet;" | "Ljava/util/concurrent/ConcurrentHashMap$KeySetView;" => Native::Map(Default::default()),
        "Ljava/util/TreeMap;" | "Ljava/util/TreeSet;" | "Ljava/util/concurrent/ConcurrentSkipListMap;" => {
            let mut m = Box::<super::vm::JMap>::default();
            m.sorted = true;
            Native::Map(m)
        }
        _ => {
            if vm.classes[c as usize].fw {
                Native::None
            } else {
                // Guest subclasses of framework collections keep host storage too.
                let chain = vm.fw_chain(c);
                for s in chain {
                    let n = vm.name(s).to_string();
                    if n != "Ljava/lang/Object;" {
                        let cid = vm.by_name[&s];
                        let x = new_native(vm, cid);
                        if !matches!(x, Native::None) {
                            return x;
                        }
                    }
                }
                Native::None
            }
        }
    }
}

pub fn static_field(vm: &mut Vm, cls: &str, name: &str) -> VR<u64> {
    if cls.starts_with("Ljava/time/") {
        if let Some(v) = super::jtime::static_field(vm, cls, name)? {
            return Ok(v);
        }
    }
    let int = |v: i32| v as u32 as u64;
    Ok(match (cls, name) {
        ("Landroid/os/Build$VERSION;", "SDK_INT") => int(30),
        ("Landroid/os/Build$VERSION;", "RELEASE") => vm.intern("11")? as u64,
        ("Landroid/os/Build$VERSION;", "CODENAME") => vm.intern("REL")? as u64,
        ("Landroid/os/Build;", "MODEL" | "DEVICE" | "PRODUCT" | "HARDWARE" | "BOARD") => vm.intern("KITE")? as u64,
        ("Landroid/os/Build;", "MANUFACTURER" | "BRAND") => vm.intern("KITE")? as u64,
        ("Landroid/os/Build;", "FINGERPRINT") => vm.intern("kite/kite/kite:11/KITE/1:user/release-keys")? as u64,
        ("Landroid/os/Build;", "SUPPORTED_ABIS") => {
            let s = vm.intern("arm64-v8a")?;
            vm.ref_array("[Ljava/lang/String;", vec![s])? as u64
        }
        ("Landroid/os/Build;", "CPU_ABI") => vm.intern("arm64-v8a")? as u64,
        ("Ljava/lang/Boolean;", "TRUE" | "FALSE") => super::jlib::boxed(vm, "Ljava/lang/Boolean;", (name == "TRUE") as u64)? as u64,
        ("Ljava/lang/Integer;", "TYPE") | ("Ljava/lang/Float;", "TYPE") | ("Ljava/lang/Long;", "TYPE")
        | ("Ljava/lang/Double;", "TYPE") | ("Ljava/lang/Boolean;", "TYPE") | ("Ljava/lang/Void;", "TYPE")
        | ("Ljava/lang/Character;", "TYPE") | ("Ljava/lang/Short;", "TYPE") | ("Ljava/lang/Byte;", "TYPE") => {
            let p = match cls {
                "Ljava/lang/Character;" => "C",
                "Ljava/lang/Short;" => "S",
                "Ljava/lang/Byte;" => "B",
                "Ljava/lang/Integer;" => "I",
                "Ljava/lang/Float;" => "F",
                "Ljava/lang/Long;" => "J",
                "Ljava/lang/Double;" => "D",
                "Ljava/lang/Boolean;" => "Z",
                _ => "V",
            };
            let c = vm.class_named(p)?;
            vm.class_obj(c)? as u64
        }
        ("Ljava/lang/System;", "out" | "err") => vm.alloc("Ljava/io/PrintStream;")? as u64,
        ("Ljava/lang/String;", "CASE_INSENSITIVE_ORDER") => vm.alloc("Ljava/lang/String$CaseInsensitiveComparator;")? as u64,
        ("Ljava/util/Locale;", _) => {
            let r = vm.alloc("Ljava/util/Locale;")?;
            let tag = match name {
                "US" | "ENGLISH" | "ROOT" => "en-US",
                "UK" => "en-GB",
                "GERMAN" | "GERMANY" => "de-DE",
                "FRENCH" | "FRANCE" => "fr-FR",
                _ => "en-US",
            };
            let s = vm.intern(tag)?;
            vm.xset(r, "tag", s as u64);
            r as u64
        }
        ("Ljava/util/Collections;", "EMPTY_LIST" | "EMPTY_SET" | "EMPTY_MAP") => {
            vm.alloc(if name == "EMPTY_MAP" { "Ljava/util/HashMap;" } else { "Ljava/util/ArrayList;" })? as u64
        }
        ("Ljava/lang/Math;", "PI") => std::f64::consts::PI.to_bits(),
        ("Ljava/lang/Math;", "E") => std::f64::consts::E.to_bits(),
        ("Ljava/util/concurrent/TimeUnit;", _) => {
            let r = vm.alloc("Ljava/util/concurrent/TimeUnit;")?;
            let ms: u64 = match name {
                "NANOSECONDS" => 0,
                "MICROSECONDS" => 1,
                "MILLISECONDS" => 2,
                "SECONDS" => 3,
                "MINUTES" => 4,
                "HOURS" => 5,
                _ => 6,
            };
            vm.xset(r, "unit", ms);
            r as u64
        }
        ("Landroid/graphics/Bitmap$Config;", _) | ("Landroid/graphics/Paint$Style;", _) | ("Landroid/graphics/Paint$Align;", _)
        | ("Landroid/graphics/Paint$Cap;", _) | ("Landroid/graphics/Paint$Join;", _) | ("Landroid/graphics/PorterDuff$Mode;", _)
        | ("Landroid/graphics/Typeface;", _) | ("Landroid/widget/ImageView$ScaleType;", _) | ("Landroid/text/TextUtils$TruncateAt;", _)
        | ("Landroid/graphics/Path$Direction;", _) | ("Landroid/graphics/Region$Op;", _) | ("Landroid/graphics/Shader$TileMode;", _)
        | ("Landroid/graphics/Path$FillType;", _) | ("Landroid/graphics/Matrix$ScaleToFit;", _) | ("Landroid/graphics/Canvas$EdgeType;", _)
        | ("Landroid/os/AsyncTask;", _) | ("Landroid/text/Layout$Alignment;", _) => {
            let r = vm.alloc(cls)?;
            let s = vm.intern(name)?;
            vm.xset(r, "name", s as u64);
            r as u64
        }
        ("Landroid/os/Looper;", _) | ("Landroid/content/res/Configuration;", _) => 0,
        ("Landroid/view/View;", "EMPTY_STATE_SET" | "PRESSED_ENABLED_STATE_SET" | "ENABLED_STATE_SET") => vm.new_array("[I", 0)? as u64,
        ("Landroid/util/Patterns;", _) => vm.alloc("Ljava/util/regex/Pattern;")? as u64,
        ("Landroid/provider/Settings$System;", _) | ("Landroid/provider/MediaStore$Images$Media;", _) => vm.intern(name)? as u64,
        ("Ljava/nio/ByteOrder;", _) => {
            let r = vm.alloc(cls)?;
            vm.xset(r, "little", (name == "LITTLE_ENDIAN") as u64);
            r as u64
        }
        ("Ljava/nio/charset/StandardCharsets;", _) => vm.intern(name)? as u64,
        ("Ljava/util/concurrent/Executors;", _) | ("Ljava/lang/Void;", _) => 0,
        ("Landroid/R$styleable;", _) | ("Lcom/android/internal/R$styleable;", _) => vm.new_array("[I", 0)? as u64,
        _ => super::droid::static_field(vm, cls, name)?,
    })
}

/// Reads of public fields on framework objects (Rect.left, Message.what, ...).
pub fn field_read(vm: &mut Vm, o: Ref, name: Sym) -> VR<u64> {
    if let Some(v) = vm.o(o)?.x.as_ref().and_then(|m| m.get(&name)) {
        return Ok(*v);
    }
    let n = vm.name(name).to_string();
    let cls = vm.class_name_of(o);
    super::droid::field_default(vm, o, &cls, &n)
}
pub fn field_written(vm: &mut Vm, o: Ref, name: Sym) -> VR<()> {
    let n = vm.name(name).to_string();
    super::droid::field_written(vm, o, &n)
}
